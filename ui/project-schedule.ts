const weekdays = ['sunday', 'monday', 'tuesday', 'wednesday', 'thursday', 'friday', 'saturday'];
const russianDays = ['воскресенье', 'понедельник', 'вторник', 'среду', 'четверг', 'пятницу', 'субботу'];

export type Recurrence = { day: number; hour: number; minute: number };
export type ProjectSchedule = Recurrence & {
  id: string;
  folder: string;
  chatId: string;
  prompt: string;
  enabled: boolean;
  next: number;
  dispatch?: { id: string; retryAt: number };
};

export function parseSchedule(text: string): (Recurrence & { prompt: string }) | undefined {
  const pattern = new RegExp(
    '^(?:schedule(?: a task)?[: ]+|(?:поставь|запланируй) задачу[: ]+)?' +
    '(?:every (' + weekdays.join('|') + '|day)|daily|кажд(?:ый|ую|ое) (' +
    russianDays.join('|') + '|день)|ежедневно)\\s+(?:at|в)\\s+' +
    '(\\d{1,2})(?::(\\d{2}))?(?:[ \\t]*(am|pm))?\\s*[,.:—–-]?\\s+([\\s\\S]+)$', 'iu');
  const match = pattern.exec(text.trim());
  if (!match) return;
  const [, englishDay, russianDay, hours, minutes, meridiem, prompt] = match;
  const hour = Number(hours);
  const minute = Number(minutes || 0);
  if (hour > 23 || minute > 59 || (meridiem && (hour < 1 || hour > 12)) || !prompt.trim()) return;
  return {
    day: englishDay ? weekdays.indexOf(englishDay.toLowerCase()) : russianDays.indexOf(russianDay?.toLowerCase()),
    hour: meridiem ? hour % 12 + (meridiem.toLowerCase() === 'pm' ? 12 : 0) : hour,
    minute,
    prompt: prompt.trim(),
  };
}

export function nextSchedule(schedule: Recurrence, after = Date.now()) {
  const date = new Date(after);
  const days = schedule.day < 0 ? 0 : (schedule.day - date.getDay() + 7) % 7;
  date.setDate(date.getDate() + days);
  date.setHours(schedule.hour, schedule.minute, 0, 0);
  if (+date <= after) {
    date.setDate(date.getDate() + (schedule.day < 0 ? 1 : 7));
    date.setHours(schedule.hour, schedule.minute, 0, 0);
  }
  return +date;
}

export function scheduleLabel(schedule: Recurrence) {
  const time = new Intl.DateTimeFormat(undefined, { hour: 'numeric', minute: '2-digit' });
  return `Every ${weekdays[schedule.day] ? weekdays[schedule.day].replace(/^./, c => c.toUpperCase()) : 'day'} at ${time.format(new Date(2000, 0, 1, schedule.hour, schedule.minute))}`;
}

export const scheduleStorageKey = 'annacode-project-schedules';

export function readProjectSchedules(): ProjectSchedule[] {
  try {
    const data = JSON.parse(localStorage.getItem(scheduleStorageKey) ?? '[]');
    return Array.isArray(data) ? data : [];
  } catch {
    return [];
  }
}
