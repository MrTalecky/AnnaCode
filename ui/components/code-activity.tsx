import { useMemo, useState } from 'react';
import { ActivityHeatmap, type ActivityDay } from './arc/activity-heatmap/activity-heatmap';
import { AnimatedChoices } from './animated-choices';
import { localDate, messageActivity, type Chat } from '../sessions';

type Range = 'all' | '30' | '7';
type ActivityView = 'activity' | 'models';

const ranges = [{ value: 'all', label: 'All' }, { value: '30', label: '30d' }, { value: '7', label: '7d' }] as const;
const views = [{ value: 'activity', label: 'Overview' }, { value: 'models', label: 'Models' }] as const;

export function CodeActivity({ chats }: { chats: Chat[] }) {
  const [range, setRange] = useState<Range>('all');
  const [view, setView] = useState<ActivityView>('activity');
  const activity = useMemo(() => messageActivity(chats.filter(chat => chat.mode === 'code')), [chats]);
  const today = new Date();
  const end = localDate(today);
  const dayCount = range === 'all' ? 182 : Number(range);
  const start = localDate(new Date(today.getFullYear(), today.getMonth(), today.getDate() - dayCount + 1));
  const filtered = range === 'all' ? activity : activity.filter(item => item.date && item.date >= start && item.date <= end);
  const counts = new Map<string, number>();
  const models = new Map<string, number>();
  for (const item of filtered) {
    if (item.date) counts.set(item.date, (counts.get(item.date) ?? 0) + 1);
    if (item.model) models.set(item.model, (models.get(item.model) ?? 0) + 1);
  }
  const days: ActivityDay[] = Array.from({ length: dayCount }, (_, index) => {
    const date = localDate(new Date(today.getFullYear(), today.getMonth(), today.getDate() - dayCount + 1 + index));
    return { date, count: counts.get(date) ?? 0 };
  });
  const sessionCount = new Set(filtered.map(item => item.session)).size;
  const orderedModels = [...models].sort(([first, a], [second, b]) => b - a || first.localeCompare(second));
  const period = range === 'all' ? 'the last 26 weeks' : `the last ${dayCount} days`;

  return <section className="code-activity" aria-label="Code activity">
    <header className="code-activity-header">
      <h2>Code activity</h2>
      <div className="code-activity-controls">
        <AnimatedChoices label="Code activity view" choices={views} value={view} onChange={setView} />
        <AnimatedChoices label="Code activity range" choices={ranges} value={range} onChange={setRange} />
      </div>
    </header>
    {view === 'activity' ? <>
      <dl className="code-activity-metrics">
        <div><dt>Sessions</dt><dd>{sessionCount.toLocaleString()}</dd></div>
        <div><dt>Messages</dt><dd>{filtered.length.toLocaleString()}</dd></div>
        <div><dt>Active days</dt><dd>{counts.size.toLocaleString()}</dd></div>
      </dl>
      <ActivityHeatmap className="code-heatmap" days={days} period={period} label={`Code messages in ${period}`}
        unit={{ one: 'message', other: 'messages' }} weekStartsOn={1} />
    </> : orderedModels.length ? <ul className="code-activity-models">
      {orderedModels.map(([model, count]) => <li key={model}><span>{model}</span><strong>{count.toLocaleString()}</strong></li>)}
    </ul> : <p className="subtle code-activity-empty">Model activity appears after you send a message in Code.</p>}
  </section>;
}
