import { Activity, Gauge, RefreshCw } from 'lucide-react';
import { useEffect, useState } from 'react';
import { listUsage, type UsageLimits, type UsageModel, type UsageSnapshot, type UsageTokens, type UsageTurn } from '../desktop';
import { localDate, messageActivity, type Chat } from '../sessions';
import { AnimatedChoices } from './animated-choices';
import { Button } from './arc/button/button';

const periods = [{ value: '7', label: '7 days' }, { value: '30', label: '30 days' }, { value: 'all', label: 'All time' }] as const;
const views = [{ value: 'models', label: 'By model' }, { value: 'sessions', label: 'By session' }] as const;
const splits = [{ value: 'total', label: 'Total' }, { value: 'workspace', label: 'Chat / Code' }] as const;
type ActivityDay = { date: Date; chat: number; code: number };

type Totals = Pick<UsageTurn, 'attempts' | 'completed' | 'input' | 'output'>;

function summarize(turns: UsageTurn[]) {
  const sums = { cache_read: { tokens: 0, responses: 0 }, cache_write: { tokens: 0, responses: 0 }, attempts: 0, completed: 0, input: { tokens: 0, responses: 0 }, output: { tokens: 0, responses: 0 } };
  for (const turn of turns) {
    sums.attempts += turn.attempts;
    sums.completed += turn.completed;
    for (const field of ['input', 'output', 'cache_read', 'cache_write'] as const) {
      if (!turn[field]) continue;
      sums[field].tokens += turn[field].tokens;
      sums[field].responses += turn[field].responses;
    }
  }
  return sums;
}

function tokens(count: UsageTokens, attempts: number) {
  return <>
    <strong>{count.responses ? count.tokens.toLocaleString() : 'Unavailable'}</strong>
    {attempts > 0 && <small>{count.responses.toLocaleString()} of {attempts.toLocaleString()} reported</small>}
  </>;
}

function metrics(totals: Totals) {
  return <>
    <td><strong>{totals.attempts ? totals.attempts.toLocaleString() : 'Unavailable'}</strong>
      {totals.attempts > 0 && <small>{totals.completed.toLocaleString()} completed</small>}</td>
    <td>{tokens(totals.input, totals.attempts)}</td>
    <td>{tokens(totals.output, totals.attempts)}</td>
  </>;
}

function limitsText(limit: number | null, remaining: number | null) {
  if (limit == null) return remaining == null ? 'Unavailable' : `${remaining.toLocaleString()} remaining · limit unavailable`;
  if (remaining == null) return `${limit.toLocaleString()} limit · remaining unavailable`;
  return `${remaining.toLocaleString()} of ${limit.toLocaleString()} remaining`;
}

function resetTime(value: string | null | undefined, at: number) {
  if (!value) return;
  const units: Record<string, number> = { ms: 1, s: 1000, m: 60_000, h: 3_600_000, d: 86_400_000 };
  const parts = [...value.matchAll(/(\d+(?:\.\d+)?)(ms|[smhd])/g)];
  const timestamp = parts.map(part => part[0]).join('') === value
    ? at + parts.reduce((total, [, count, unit]) => total + Number(count) * units[unit], 0)
    : /^\d{4}-\d{2}-\d{2}T/.test(value) ? Date.parse(value) : NaN;
  if (!Number.isFinite(new Date(timestamp).getTime())) return;
  return new Date(timestamp).toLocaleString();
}

function LimitMeter({ name, limit, remaining, reset, at }: {
  name: string; limit: number | null; remaining: number | null; reset?: string | null; at: number;
}) {
  const used = limit && remaining != null && remaining <= limit ? Math.round((limit - remaining) * 100 / limit) : null;
  const resetsAt = resetTime(reset, at);
  return <div className="usage-meter" data-tone={used != null && used >= 90 ? 'warning' : undefined}>
    <div><strong>{name}</strong><small>{limitsText(limit, remaining)}</small>{resetsAt && <small>Reset reported for {resetsAt}</small>}</div>
    {used != null && <>
      <meter min={0} max={100} value={used} aria-label={name + ' used'} />
      <span>{used}% used</span>
    </>}
  </div>;
}

function ProviderLimits({ models, limits, responses }: {
  models: UsageModel[]; limits: Map<string, UsageLimits>; responses: Set<string>;
}) {
  return <section className="usage-section" aria-label="Provider limits">
    <h3><Gauge size={17} aria-hidden="true" />Provider limits</h3>
    {!models.length && <p className="subtle">Rate limits appear here when a model response supplies them.</p>}
    <ul className="usage-limits">
      {models.map(model => {
        const reading = limits.get(model.key);
        return <li key={model.key}>
          <div className="usage-limit-heading"><div><strong>{model.name}</strong><small>{model.provider}</small></div>
            <small>{reading ? 'Response headers · ' + new Date(reading.at).toLocaleString()
              : responses.has(model.key) ? 'Rate-limit headers not reported' : 'No completed response to read limits from'}</small>
          </div>
          {reading && <>
            <LimitMeter name="Requests" limit={reading.values.requests} remaining={reading.values.requests_remaining} reset={reading.values.requests_reset} at={reading.at} />
            <LimitMeter name="Tokens" limit={reading.values.tokens} remaining={reading.values.tokens_remaining} reset={reading.values.tokens_reset} at={reading.at} />
          </>}
        </li>;
      })}
    </ul>
    <p className="settings-intro">Account cost, credits and billing limits are unavailable through the model responses used here.</p>
  </section>;
}

function RequestActivity({ days }: { days: ActivityDay[] }) {
  const [split, setSplit] = useState<typeof splits[number]['value']>('total');
  const maximum = Math.max(...days.map(day => day.chat + day.code), 1);
  return <section className="usage-section" aria-label="Local request activity">
    <div className="usage-section-heading"><h3><Activity size={17} aria-hidden="true" />Request activity</h3>
      <AnimatedChoices label="Chart grouping" choices={splits} value={split} onChange={setSplit} /></div>
    <p className="settings-intro">Requests on this Mac over the last 7 days</p>
    <ul className="usage-activity" aria-label="Daily requests">
      {days.map(({ date, chat, code }) => {
        const label = date.toLocaleDateString(undefined, { weekday: 'short' });
        const count = chat + code;
        const detail = `${date.toLocaleDateString()} · ${count} requests (${chat} Chat, ${code} Code)`;
        return <li key={localDate(date)} title={detail} aria-label={detail}>
          <span className="usage-activity-count" aria-hidden="true">{count || '–'}</span>
          <span className="usage-activity-track" aria-hidden="true">
            {split === 'total' ? <span style={{ height: `${100 * count / maximum}%` }} /> : <>
              <span style={{ height: `${100 * chat / maximum}%` }} />
              <span className="usage-activity-code" style={{ height: `${100 * code / maximum}%` }} />
            </>}
          </span>
          <span aria-hidden="true">{label}</span>
        </li>;
      })}
    </ul>
    {split === 'workspace' && <p className="usage-activity-legend"><span>Chat</span><span>Code</span></p>}
  </section>;
}

export function UsageSettings({ chats }: { chats: Chat[] }) {
  const [snapshot, setSnapshot] = useState<UsageSnapshot>();
  const [error, setError] = useState('');
  const [loading, setLoading] = useState(true);
  const [refresh, setRefresh] = useState(0);
  const [period, setPeriod] = useState<typeof periods[number]['value']>('7');
  const [view, setView] = useState<typeof views[number]['value']>('models');
  const [mode, setMode] = useState('all');
  const [model, setModel] = useState('');

  useEffect(() => {
    let current = true;
    listUsage().then(result => {
      if (current) { setSnapshot(result); setError(''); }
    }).catch(problem => {
      if (current) setError(problem instanceof Error ? problem.message : String(problem));
    }).finally(() => {
      if (current) setLoading(false);
    });
    return () => { current = false; };
  }, [refresh]);

  const today = new Date();
  const end = localDate(today);
  const start = period === 'all' ? '' : localDate(new Date(today.getFullYear(), today.getMonth(), today.getDate() - Number(period) + 1));
  const inPeriod = (date: string | null) => !start || !!date && date >= start && date <= end;
  const bySession = new Map((snapshot?.sessions ?? []).map(session => [session.id, session.turns]));
  const days = new Map<string, ActivityDay>(Array.from({ length: 7 }, (_, index) => {
    const date = new Date(today.getFullYear(), today.getMonth(), today.getDate() - 6 + index);
    return [localDate(date), { date, chat: 0, code: 0 }];
  }));
  const messages = new Map<string, number>();
  for (const entry of messageActivity(chats)) {
    if (inPeriod(entry.date)) messages.set(entry.session, (messages.get(entry.session) ?? 0) + 1);
  }
  const eligible = chats.filter(chat => mode === 'all' || mode === chat.mode);
  const modelOptions = new Map<string, UsageModel>();
  const limits = new Map<string, UsageLimits>();
  const responses = new Set<string>();
  const modelTurns = new Map<string, UsageTurn[]>();
  const rows = eligible.map(chat => {
    const turns: UsageTurn[] = [];
    for (const turn of bySession.get(chat.id) ?? []) {
      const key = turn.model.key;
      modelOptions.set(key, turn.model);
      if (turn.completed) responses.add(key);
      if (turn.rate_limits && (limits.get(key)?.at ?? 0) <= turn.rate_limits.at) limits.set(key, turn.rate_limits);
      if (model && key !== model) continue;
      const date = localDate(new Date(turn.at));
      const day = days.get(date);
      if (day) day[chat.mode] += turn.attempts;
      if (!inPeriod(date)) continue;
      const group = modelTurns.get(key) ?? [];
      group.push(turn);
      modelTurns.set(key, group);
      turns.push(turn);
    }
    return { chat, totals: summarize(turns), messages: model ? null : messages.get(chat.id) ?? 0 };
  }).filter(row => row.totals.attempts || row.messages);
  const models = [...modelOptions.values()].sort((a, b) => a.name.localeCompare(b.name) || a.provider.localeCompare(b.provider));
  const totals = summarize([...modelTurns.values()].flat());

  return <>
    <div className="usage-controls">
      <AnimatedChoices label="Usage period" choices={periods} value={period} onChange={setPeriod} />
      <Button type="button" size="sm" variant="secondary" disabled={loading} onClick={() => {
        setLoading(true);
        setError('');
        setRefresh(count => count + 1);
      }}><RefreshCw size={14} aria-hidden="true" />Refresh</Button>
    </div>
    <p className="settings-intro" role="status">{loading ? 'Reading local usage…'
      : snapshot ? `Local snapshot · ${new Date(snapshot.loaded_at).toLocaleString()}` : 'Local usage is unavailable.'}</p>
    {error && <p className="activity-error" role="alert">{snapshot ? 'Refresh failed. Showing the previous snapshot. ' : 'Could not load usage. '}{error}</p>}
    <div className="usage-controls">
      <label>Session type <select value={mode} onChange={event => {
        setMode(event.currentTarget.value);
        setModel('');
      }}><option value="all">Chat and Code</option><option value="chat">Chat</option><option value="code">Code</option></select></label>
      <label>Model <select value={model} onChange={event => setModel(event.currentTarget.value)}>
        <option value="">All models</option>
        {models.map(item => <option key={item.key} value={item.key}>{item.name} · {item.provider}</option>)}
      </select></label>
    </div>
    <ProviderLimits models={models.filter(item => !model || item.key === model)} limits={limits} responses={responses} />
    {snapshot && <RequestActivity days={[...days.values()]} />}
    <section className="usage-section" aria-label="Usage breakdown">
    <h3>Usage breakdown</h3>
    <dl className="usage-summary">
      <div><dt>Recorded requests</dt><dd>{snapshot ? totals.attempts.toLocaleString() : '—'}</dd></div>
      <div><dt>Input tokens</dt><dd>{tokens(totals.input, totals.attempts)}</dd></div>
      <div><dt>Input read from cache</dt><dd>{tokens(totals.cache_read, totals.attempts)}</dd></div>
      <div><dt>Input written to cache</dt><dd>{tokens(totals.cache_write, totals.attempts)}</dd></div>
      <div><dt>Output tokens</dt><dd>{tokens(totals.output, totals.attempts)}</dd></div>
    </dl>
    <p className="settings-intro">Requests are counted locally during each turn. Tokens are summed from provider responses that report them. A failed or interrupted request may have no token counts.</p>
    <AnimatedChoices label="Usage breakdown" choices={views} value={view} onChange={setView} />
    <div className="usage-table-scroll">
      <table className="usage-table" aria-label={view === 'models' ? 'Usage by model' : 'Usage by session'}>
        <thead><tr><th scope="col">{view === 'models' ? 'Model' : 'Session'}</th>
          {view === 'sessions' && !model && <th scope="col">Messages</th>}
          <th scope="col">Requests</th><th scope="col">Input tokens</th><th scope="col">Output tokens</th>
        </tr></thead>
        <tbody>
          {view === 'models' ? models.filter(item => modelTurns.has(item.key)).map(item =>
            <tr key={item.key}>
              <th scope="row">{item.name}<small>{item.provider}</small></th>
              {metrics(summarize(modelTurns.get(item.key) ?? []))}
            </tr>) : rows.map(row =>
            <tr key={row.chat.id}>
              <th scope="row">{row.chat.title}<small>{row.chat.mode === 'code' ? 'Code' : 'Chat'}{row.chat.archived ? ' · Archived' : ''}</small></th>
              {row.messages !== null && <td>{row.messages.toLocaleString()}</td>}
              {metrics(row.totals)}
            </tr>)}
        </tbody>
      </table>
    </div>
    {(view === 'models' ? !modelTurns.size : !rows.length) && <p className="subtle">No recorded usage for these filters.</p>}
    {view === 'sessions' && <p className="settings-intro">Messages come from local chat history. Model requests and tokens are available from the start of usage tracking.</p>}
    </section>
    <p className="settings-intro">Refresh reads this device's records. Incognito, title generation and background memory updates are outside these totals.</p>
  </>;
}
