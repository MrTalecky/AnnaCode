// A line is the smallest disclosure unit in the workspace notes editor.
const stopWords = new Set(('what which when where does with that this about tell please remember saved notes memory workspace my your the and for ' +
  'какой какая какие когда меня моей моего моих про что мне как для это расскажи напомни пожалуйста заметках памяти').split(' '));

function words(text: string) {
  return (text.normalize('NFKC').toLocaleLowerCase().replaceAll('ё', 'е').match(/[\p{L}\p{N}]+/gu) ?? [])
    .filter(word => word.length >= 3 && !stopWords.has(word))
    .map(word => word.length > 4 && /^[а-я]+$/u.test(word) ? word.replace(/(?:ами|ями|ой|ей|ом|ем|ы|и|а|я|у|ю|е)$/u, '') : word);
}

export function suppressedTopicCommand(text: string) {
  const match = /^(?:не поднимай (?:больше )?тему|перестань поднимать тему|don['’]t bring up|stop bringing up)\s+([\p{L}\p{N}][\p{L}\p{N} -]{0,79})[.!]?$/iu.exec(text.trim());
  if (match && words(match[1]).length) return match[1].trim();
}

function directQuestions(prompt: string) {
  return (prompt.match(/[^.!?？\n]+[.!?？]?/gu) ?? []).map(part => part.trim()).filter(part =>
    /[?？]$/u.test(part) || /^(?:tell me|remind me|напомни|расскажи|покажи)\s/iu.test(part));
}

export function withheldTopicWords(prompt: string, suppressed: string[]) {
  const asked = directQuestions(prompt).map(part => new Set(words(part)));
  return suppressed.map(words).filter(topic => topic.length && !asked.some(part => topic.every(word => part.has(word))));
}

export function selectWorkspaceNotes(notes: string, prompt: string, suppressed: string[]) {
  const query = new Set(words(prompt));
  const withheld = withheldTopicWords(prompt, suppressed);
  const questions = directQuestions(prompt);
  const generic = new Set("you know from prefer preference preferred откуда знаешь предпочитаю предпочитает пользователь".split(" "));
  const personalQuestions = questions.filter(part =>
    /(?:^|\s)(?:my|our|me|i(?=\s+(?:prefer|use|chose)\b)|я(?=\s+(?:предпочитаю|использую|выбра[лн]))|мой|мо[яиёе]|моей|моего|моих|наш[аи]?|мне|нас)(?=\s|[?.!,]|$)/iu.test(part)).map(part => words(part).filter(key => !generic.has(key)));
  const mentioned = (topic: string, tokens: Set<string>) => {
    const keys = words(topic);
    return keys.length > 0 && keys.every(word => tokens.has(word));
  };
  const provenance = /^(?:откуда ты знаешь|how do you know|how did you know)\s/iu.test(prompt.trim());
  return notes.split(/\r?\n/u).map(line => line.trim()).filter(line => {
    if (!line) return false;
    const keys = new Set(words(line));
    if (withheld.some(topic => topic.every(word => keys.has(word)))) return false;
    const label = line.match(/^([^:]{1,80}):\s+\S/u)?.[1];
    if (label && mentioned(label, query)) return true;
    if (provenance && personalQuestions.some(tokens => tokens.some(word => word.length >= 4 && keys.has(word)))) return true;
    if (label) return false;
    // Legacy free-text notes have no declared topic. Require a personal lookup.
    return personalQuestions.some(tokens => tokens.some(word => keys.has(word)));
  }).join('\n');
}
