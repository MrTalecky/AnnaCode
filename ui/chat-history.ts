import { completedReplies, type Chat, type Entry } from './sessions';

type Author = 'user' | 'assistant';
type DateKind = 'message' | 'turn';
type RecentPeriod = 'today' | 'yesterday' | 'last_week' | 'last_seven_days';
export type HistoryRequest =
  | { kind: 'search'; query: string; chat_id?: string | null; author?: Author | null; after?: string | null; before?: string | null; offset?: number }
  | { kind: 'read'; chat_id: string; message_id: string; match_offset?: number | null; offset?: number }
  | { kind: 'recent'; period?: RecentPeriod | null; after?: string | null; before?: string | null; limit?: number | null; offset?: number };
export type HistoryMessage = {
  chat_id: string;
  message_id: string;
  chat_title: string;
  author: Author;
  date: string | null;
  date_kind: DateKind | null;
  text: string;
  match_offset?: number;
};
export type HistoryResult = {
  messages: HistoryMessage[];
  chats?: { chat_id: string; chat_title: string; last_message_id: string; last_activity_date: string | null }[];
  next_offset: number | null;
  scope: 'project' | 'unassigned' | 'workspace';
};
export type HistoryAnchor = { chatId: string; messageId: string };
export type HistorySource = Pick<HistoryMessage, 'chat_id' | 'message_id' | 'author' | 'date' | 'date_kind'>;

const anchorPattern = /^chat-history:\/\/([a-f\d]{32})\/([a-f\d]{32})$/i;
const validId = /^[a-f\d]{32}$/i;
const pageSize = 6;

export function historyAnchor(href?: string): HistoryAnchor | undefined {
  const match = href?.match(anchorPattern);
  return match ? { chatId: match[1], messageId: match[2] } : undefined;
}

function localDate(at: number) {
  const date = new Date(at);
  return [date.getFullYear(), date.getMonth() + 1, date.getDate()]
    .map((part, index) => String(part).padStart(index === 0 ? 4 : 2, '0')).join('-');
}

function validDate(value: string) {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(value)) return false;
  const time = Date.parse(value + 'T12:00:00');
  return Number.isFinite(time) && localDate(time) === value;
}

function dateRange(after?: string | null, before?: string | null) {
  if ((after && !validDate(after)) || (before && !validDate(before)) || (after && before && after > before)) {
    throw new Error('Use an inclusive date range in YYYY-MM-DD format.');
  }
}

function periodDates(period: RecentPeriod) {
  const today = new Date();
  today.setHours(12, 0, 0, 0);
  const day = (delta: number) => {
    const date = new Date(today);
    date.setDate(today.getDate() + delta);
    return localDate(date.getTime());
  };
  switch (period) {
    case 'today': return { after: day(0), before: day(0) };
    case 'yesterday': return { after: day(-1), before: day(-1) };
    case 'last_seven_days': return { after: day(-6), before: day(0) };
    case 'last_week': {
      const monday = -((today.getDay() + 6) % 7);
      return { after: day(monday - 7), before: day(monday - 1) };
    }
  }
}

function messageText(entry: Entry, completed: Map<string, unknown>) {
  if (entry.kind === 'user' || entry.kind === 'agent-message' || (entry.kind === 'agent' && completed.has(entry.id))) return entry.text.trim();
  return '';
}

function dated(at?: number): at is number {
  return Number.isFinite(at) && Math.abs(at!) <= 8.64e15;
}

function messages(chat: Chat, excluded: ReadonlySet<string>) {
  const result: (HistoryMessage & { at?: number })[] = [];
  const completed = completedReplies(chat.entries);
  const userTimes = new Map<string, number>();
  let latestUser: Extract<Entry, { kind: 'user' }> | undefined;
  for (const entry of chat.entries) {
    if (entry.kind === 'user') {
      latestUser = entry;
      if (dated(entry.at)) userTimes.set(entry.id, entry.at);
    }
    if (!validId.test(entry.id) || !validId.test(chat.id)) continue;
    if (entry.kind !== 'user' && entry.kind !== 'agent' && entry.kind !== 'agent-message') continue;
    const related = entry.kind === 'user' ? entry.id
      : entry.replyTo ?? (entry.kind === 'agent' ? completed.get(entry.id)?.id : latestUser?.id);
    if (related && excluded.has(related)) continue;
    const text = messageText(entry, completed);
    if (!text) continue;
    const messageDate = dated(entry.at) ? entry.at : undefined;
    const at = messageDate ?? (related ? userTimes.get(related) : undefined);
    result.push({
      chat_id: chat.id, message_id: entry.id, chat_title: chat.title.slice(0, 160),
      author: entry.kind === 'user' ? 'user' : 'assistant',
      date: at === undefined ? null : localDate(at),
      date_kind: messageDate === undefined ? (at === undefined ? null : 'turn') : 'message',
      text, at,
    });
  }
  return result;
}

export function findHistorySource(chat: Chat, messageId: string): HistorySource | undefined {
  const match = messages(chat, new Set()).find(message => message.message_id === messageId);
  if (!match) return;
  const { chat_id, message_id, author, date, date_kind } = match;
  return { chat_id, message_id, author, date, date_kind };
}

function excerpt(text: string, start: number, limit: number) {
  const end = nextBoundary(text, start + limit);
  return (start > 0 ? '…' : '') + text.slice(start, end).trim() + (end < text.length ? '…' : '');
}

function nextBoundary(text: string, end: number) {
  const next = text.charCodeAt(end);
  return next >= 0xdc00 && next <= 0xdfff ? end - 1 : end;
}

function originalOffset(text: string, lower: string, offset: number) {
  if (lower.length === text.length) return offset;
  let original = 0;
  let remaining = offset;
  for (const char of text) {
    remaining -= char.toLowerCase().length;
    if (remaining < 0) break;
    original += char.length;
  }
  return original;
}

// Preserve UTF-16 offsets for the original-message reader.
function searchable(text: string) {
  return text.toLowerCase().replace(/[‐‑‒–−]/gu, '-');
}

function termFinder(term: string) {
  if (!/^[a-z][a-z0-9_]+-\d+$/u.test(term)) return (text: string) => text.indexOf(term);
  // Only ASCII identifier characters and digits pass the check above.
  const key = new RegExp(`(?<![a-z0-9_])${term}(?![a-z0-9_])`, 'u');
  return (text: string) => text.search(key);
}

export function pickHistory(chats: Chat[], request: HistoryRequest, originId?: string, excluded: ReadonlySet<string> = new Set()): HistoryResult {
  const origin = chats.find(chat => chat.id === originId);
  if (originId && !origin) throw new Error('The originating chat is unavailable.');
  const accessible = origin ? chats.filter(chat => chat.folder === origin.folder) : chats;
  const scope = origin ? (origin.folder ? 'project' : 'unassigned') : 'workspace';
  if (request.kind === 'recent') {
    const { after, before } = request.period ? periodDates(request.period) : request;
    dateRange(after, before);
    const offset = request.offset ?? 0;
    const limit = request.limit ?? pageSize;
    const recent = accessible.filter(item => item.id !== originId).flatMap(chat => {
      const entries = messages(chat, excluded);
      const last = entries.at(-1);
      if (!last) return [];
      const lastDated = entries.findLast(entry => entry.at !== undefined);
      const date = lastDated?.date ?? null;
      if ((after || before) && (!date || (after && date < after) || (before && date > before))) return [];
      return [{ chat_id: chat.id, chat_title: last.chat_title, last_message_id: last.message_id,
        last_activity_date: date, at: lastDated?.at }];
    }).sort((a, b) => (b.at ?? -Infinity) - (a.at ?? -Infinity) || a.chat_id.localeCompare(b.chat_id));
    return {
      messages: [],
      chats: recent.slice(offset, offset + limit).map(({ at: _, ...chat }) => chat),
      next_offset: offset + limit < recent.length ? offset + limit : null,
      scope,
    };
  }
  if (request.kind === 'read') {
    const chat = accessible.find(item => item.id === request.chat_id);
    if (!chat) throw new Error('This message is outside the accessible chat history.');
    const entries = messages(chat, excluded);
    const index = entries.findIndex(entry => entry.message_id === request.message_id);
    if (index < 0) throw new Error('This message is no longer available.');
    const offset = nextBoundary(entries[index].text, request.match_offset ?? request.offset ?? 0);
    if (offset >= entries[index].text.length) throw new Error('The message offset is out of range.');
    const limit = 2300;
    const end = nextBoundary(entries[index].text, offset + limit);
    const page = request.offset ? [entries[index]] : entries.slice(Math.max(0, index - 2), index + 3);
    return {
      messages: page.map(({ at: _, ...entry }) => ({
        ...entry,
        text: excerpt(entry.text, entry.message_id === request.message_id ? offset : 0, limit),
      })),
      next_offset: end < entries[index].text.length ? end : null,
      scope,
    };
  }

  const { after, before, author, offset = 0 } = request;
  dateRange(after, before);
  const phrase = searchable(request.query.trim());
  const terms = [...new Set(phrase.split(/\s+/u).filter(Boolean))];
  if (!terms.length && !after && !before) return { messages: [], next_offset: null, scope };
  const finders = terms.map(termFinder);
  const candidates = request.chat_id ? accessible.filter(chat => chat.id === request.chat_id) : accessible;
  if (request.chat_id && !candidates.length) throw new Error('This chat is outside the accessible chat history.');
  const matches = candidates.flatMap(chat => messages(chat, excluded)).flatMap(entry => {
    if (author && entry.author !== author) return [];
    if ((after || before) && (!entry.date || (after && entry.date < after) || (before && entry.date > before))) return [];
    const content = searchable(entry.text);
    const positions = finders.map(find => find(content));
    if (positions.some(position => position < 0)) return [];
    const exact = phrase ? content.indexOf(phrase) : 0;
    // A phrase inside a longer issue ID must not jump ahead of a real hit.
    const direct = positions.every(pos => pos < exact + phrase.length) ? exact : -1;
    const matchStart = direct >= 0 ? direct : Math.min(...positions);
    return [{ entry, direct: direct >= 0, matchStart: originalOffset(entry.text, content, matchStart) }];
  }).sort((a, b) => Number(b.direct) - Number(a.direct) || (b.entry.at ?? 0) - (a.entry.at ?? 0)
    || a.entry.message_id.localeCompare(b.entry.message_id));
  const page = matches.slice(offset, offset + pageSize);
  return {
    messages: page.map(({ entry: { at: _, ...entry }, matchStart }) => {
      const start = nextBoundary(entry.text, Math.max(0, matchStart - 100));
      return { ...entry, text: excerpt(entry.text, start, 560), match_offset: start };
    }),
    next_offset: offset + pageSize < matches.length ? offset + pageSize : null,
    scope,
  };
}

export function historyAuthor(author: Author) {
  return author === 'user' ? 'You' : 'Agent';
}
