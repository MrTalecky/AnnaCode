import { AgentLiveLine } from './agent-stage';
import { useEffect, useState } from 'react';
import { Settings2, Check, ChevronRight, Square, X } from 'lucide-react';
import { Button } from './arc/button/button';
import { Subagent } from './thought-line';
import { actionInProgress, currentSkill } from '../activity-phases';
import type { SubagentActivity } from '../activity-trace';
import { stopSubagent } from '../desktop';
import type { Chat } from '../sessions';

type Row = { group: string; liveTurn: boolean; index: number; step: SubagentActivity; start: number; active: boolean; key: string };

export function sessionAgents(chat: Chat, running: boolean) {
  const rows: Row[] = [];
  for (let i = chat.entries.length - 1; i >= 0; i--) {
    const trace = chat.entries[i];
    if (trace.kind !== 'trace') continue;
    let index = 0;
    for (const step of trace.steps) {
      if (step.kind !== 'subagent') continue;
      rows.push({ step, group: trace.id, index: index++ % 4, liveTurn: running && trace.outcome === 'running', key: trace.id + '/' + step.id, start: trace.startedAt + step.at,
        active: running && trace.outcome === 'running' && step.outcome === 'running' });
    }
  }
  return rows;
}

const compact = new Intl.NumberFormat('en', {notation: 'compact', maximumFractionDigits: 1});
const money = (v?: number | null) => v == null ? '' : '≈$' + v.toFixed(2);
const tokens = (v?: number | null) => v == null ? '' : compact.format(v).toLowerCase();
function clock(ms: number) {
  const s = Math.max(0, Math.floor(ms / 1000));
  if (s >= 3600) return Math.floor(s / 3600) + 'h ' + Math.floor(s % 3600 / 60) + 'm';
  return Math.floor(s / 60) + ':' + String(s % 60).padStart(2, '0');
}

function AnnaBot({ index }: { index: number }) {
  // The folded A doubles as the helmet. Keep the visor and cyan crossbar legible at 24px.
  return <svg className="agent-sprite" viewBox="0 0 32 32" aria-hidden="true">
    <g fill="#159eff" stroke="#0348c9" strokeWidth="1.5" strokeLinejoin="round">
      <path d="M9 24v5h5v-5m4 0v5h5v-5M6 17H3v7h4m19-7h3v7h-4"/>
      <path d="M13 5Q16 2 19 5L27 19Q29 26 23 26H9Q3 26 5 19Z"/>
    </g>
    <path fill="#0055eb" d="M16 5q2-1 4 2l7 13q1 6-5 6H10Z"/>
    <path fill="#f3faff" d="M6 19 13 6q3-5 7 1l2 4q-4-4-7 1l-5 9Z"/>
    <path fill="#53dfff" d="M5 22q0-2 4-2l10-2q3 0 4 4c-9-1-12 5-16 3q-2-1-2-3"/>
    <path fill="#198bff" d="M18 10q3-2 5 2l4 8q2 6-6 6 4-1 1-7Z"/>
    <rect x="7" y="12" width="18" height="9" rx="4" fill="#061e59" stroke="#8aeaff" strokeWidth="1.2"/>
    <g fill="#9ef7ff">
      <rect x="11" y="14" width="2.5" height="5" rx="1.25"/>
      <rect x="18.5" y="14" width="2.5" height="5" rx="1.25"/>
    </g>
    {[
      <g><path stroke="#78e6ff" strokeWidth="1.6" d="m19 7 4-4"/><circle cx="24" cy="3" r="2" fill="#3ecbff"/></g>,
      <path fill="#0072ff" stroke="#7eeaff" d="M10 8q5-8 11 0l5 2H10Z"/>,
      <path fill="none" stroke="#49cfff" strokeWidth="3" strokeLinejoin="round" d="M5 17v-6h3M27 17v-6h-3"/>,
      <path fill="#80efff" stroke="#0072ff" d="m7 1 1.5 4L12 6.5 8.5 8 7 12 5.5 8 2 6.5 5.5 5Z"/>
    ][index]}
  </svg>;
}

export function AgentTasks({team, russian}: {team: Row[]; russian: boolean}) {
  return <section className="agent-tree">
    <strong>{russian ? 'Запущено агентов · ' + team.length : team.length + ' agents launched'}</strong>
    <ul className="agent-tasks">
      {team.map(({key,step,active}) => <li className="agent-task" key={key} data-state={active ? 'active' : step.outcome}>
        <span role="img" aria-label={step.outcome}>
          {step.outcome === 'complete' ? <Check size={14} aria-hidden="true"/> : !active && '!'}
        </span>
        <span>{step.title}</span>
      </li>)}
    </ul>
  </section>;
}

export function AgentProgress({ russian, rows, title, onOpen, fallback, extensionStatus }: {
  extensionStatus?: string; russian: boolean; rows: Row[]; title: string; onOpen: () => void; fallback: React.ReactNode;
}) {
  const [hidden, hide] = useState('');
  const current = rows.filter(row => row.group === rows[0].group && row.liveTurn);
  if (!current.length || hidden === current[0].group) return fallback;
  const done = current.filter(row => row.step.outcome === 'complete').length;
  const running = current.filter(row => row.active).length;
  const measured = current.every(row => row.step.tokens != null);
  const usage = measured ? tokens(current.reduce((total,row) => total + (row.step.tokens ?? 0), 0)) : '';
  const percent = Math.round(done / current.length * 100);
  const active = current.find(row => row.active);
  const remaining = current.length - done;
  const status = extensionStatus ? extensionStatus + (active ? ' · ' + active.step.title : '') : active ? (russian ? 'Сейчас · ' : 'Now: ') + active.step.title : remaining ? (russian ? 'Не выполнено · ' + remaining : remaining + ' unsuccessful') : (russian ? 'Задачи выполнены' : 'Tasks complete');
  return <div className="agent-progress">
    <button type="button" className="agent-progress-open" onClick={onOpen}
      aria-label={`Open Agents · ${done} of ${current.length} successful`} title={title + ' · ' + status}>
      <strong>{title}</strong>
      <span className="agent-track" aria-hidden="true">
        <i style={{ transform: `scaleX(${done / current.length})` }} />
        {current.length <= 12 && current.slice(1).map((row, i) =>
          <span key={row.key} style={{left: (i+1)*100/current.length+'%'}} />)}
        <b>{russian ? 'Задачи' : 'Tasks'} {done}/{current.length}</b>
      </span>
      <span>{percent}%</span>
      <span className="agent-totals">
        {running > 0 && (russian ? 'В работе · ' + running : running + (running === 1 ? ' task running' : ' tasks running'))}
        {usage && (running ? ' · ' : '')}{usage && usage + (russian ? ' ток.' : ' tokens')}
      </span>
      {active ? <AgentLiveLine location="team" label={status}/> : <span className="agent-now" role="status">{status}</span>}
    </button>
    <button type="button" aria-label="Hide agent progress" onClick={() => hide(current[0].group)}><X size={14}/></button>
  </div>;
}

function Summary({row}:{row:Row}) {
  const {step,active,index}=row;
  const tools=step.steps.filter(s=>s.kind==='tool');
  const action = active ? actionInProgress(step.steps) : undefined;
  const skill = active ? currentSkill(step.steps) : undefined;
  const detail = action?.extension ? action.live : skill ? 'Skill · ' + skill : action?.detail;
  const done=tools.filter(t=>t.finishedAt!==undefined).length;
  const verdict=step.verification?.verdict;
  const success=step.outcome==='complete' && (!verdict || verdict==='passed');
  const duration=active ? Date.now()-row.start : step.finishedAt===undefined ? undefined : step.finishedAt-step.at;
  const role=step.verification?'Verifier':step.editing?'Editor':step.agentId==='local-agent'?'Local':'Explorer';
  return <span className="agent-summary" data-tone={index}>
    <AnnaBot index={index}/>
    <span className="agent-info">
      <strong>{step.title}</strong>
      <span><b>{role}</b> {step.model}</span>
      <span className="agent-data"><span title={detail}>{tools.length ? done+'/'+tools.length+(tools.length===1?' tool':' tools') : 'No tools'}{detail && ' · '+detail}</span>
        <span>{[step.contextPercent != null && 'ctx '+step.contextPercent+'%', tokens(step.tokens), money(step.cost), duration !== undefined && clock(duration)].filter(Boolean).join(' · ')}</span>
      </span>
      <span className="agent-rail"><i style={{width:(success?100:active && tools.length?100*done/tools.length:0)+'%'}}/></span>
    </span>
    {active?<span className="agent-dot" aria-label="Running"/>:success?<Check size={16} aria-label="Finished"/>:
      <span className="trace-state" data-state="Error">{step.outcome==='canceled'?'Stopped':verdict==='blocked'?'Blocked':step.outcome==='running'?'Interrupted':'Error'}</span>}
  </span>;
}

function AgentRow({ row, session, turn, onReview }: {
  row: Row; session: string; turn?: string; onReview: (id: string) => void;
}) {
  const { step, active } = row;
  const [pending, setPending] = useState(false);
  const [error, setError] = useState('');
  async function stop() {
    if (!turn || pending) return;
    setPending(true);
    setError('');
    try { await stopSubagent(session, turn, step.agentId); }
    catch (e) { setError(String(e)); setPending(false); }
  }
  const controls = step.reviewId || (active && turn && !step.verification);
  return <li className="agent-item" data-active={active || undefined}>
    <Subagent step={step} running={active} summary={<Summary row={row}/>}/>
    {controls && <div className="agent-meta">
      {step.reviewId && <button className="trace-review-link" onClick={() => onReview(step.reviewId!)}>Review patch</button>}
      {active && turn && !step.verification && <Button variant="ghost" size="sm" disabled={pending}
        aria-label={'Stop ' + step.title} onClick={stop}><Square size={12}/>{pending ? 'Stopping…' : 'Stop'}</Button>}
    </div>}
    {active && error && <small role="alert">{error}</small>}
  </li>;
}

export function AgentsPanel({ onRouting, title, rows, session, turn, onClose, onReview }: {
  onRouting: (trigger: HTMLElement) => void; title: string; rows: Row[]; session: string; turn?: string; onClose: () => void; onReview: (id: string) => void;
}) {
  const running = rows.filter(row => row.active);
  const history = rows.filter(row => !row.active);
  const [collapsed, collapse] = useState(false);
  function metric(field: 'tokens' | 'cost') {
    const values = rows.flatMap(({step}) => step[field] == null ? [] : [step[field]]);
    if (!values.length) return <strong className="metric-missing" title="No usage reported for this metric">Unavailable</strong>;
    const total = values.reduce((a,b) => a+b,0);
    const partial = values.length < rows.length;
    return <strong title={values.length + ' of ' + rows.length + ' agents reported ' + field}>
      {field === 'cost' ? money(total) : tokens(total)}{partial && <small>Partial · {values.length}/{rows.length}</small>}
    </strong>;
  }
  const times = new Map<string, [number, number]>();
  for (const {group,start,step,active} of rows) {
    const end = active ? Date.now() : start + ((step.finishedAt ?? step.at)-step.at);
    const [first,last] = times.get(group) ?? [start,end];
    times.set(group,[Math.min(first,start),Math.max(last,end)]);
  }
  const elapsed = Array.from(times.values()).reduce((ms,[first,last])=>ms+last-first,0);
  const [, tick] = useState(0);
  const [limit, setLimit] = useState(20);
  useEffect(() => {
    if (!running.length) return;
    const timer = window.setInterval(() => tick(t => t + 1), 1000);
    return () => clearInterval(timer);
  }, [running.length]);
  const render = (row: Row) => <AgentRow key={row.key} row={row} session={session} turn={turn} onReview={onReview}/>;
  return <aside className="changes-panel agents-panel" aria-label="Agents">
    <header className="changes-heading"><h2>Agents</h2>
      <span role="status" aria-atomic="true">{running.length} running</span>
      <Button variant="ghost" size="sm" aria-label="Agent routing" title="Agent routing" onClick={e => onRouting(e.currentTarget)}><Settings2 size={16}/></Button>
      <Button variant="ghost" size="sm" aria-label="Close agents" onClick={onClose}><X size={16}/></Button>
    </header>
    <div className="agent-scroll">
      {!!rows.length && <>
        <h3 title={title}>{title}</h3>
        <div className="agent-stats">
          <span>Cost{metric('cost')}</span>
          <span>Tokens{metric('tokens')}</span>
          <span>Time<strong>{clock(elapsed)}</strong></span>
        </div>
        <Button size="sm" variant="ghost" aria-expanded={!collapsed} onClick={()=>collapse(!collapsed)}>{collapsed?'Expand':'Collapse'}</Button>
        <div hidden={collapsed}>
          {!!running.length && <><h4>Running · {running.length}</h4><ul aria-label="Running agents">{running.map(render)}</ul></>}
          {!!history.length && <details open className="agent-finished"><summary><ChevronRight size={14} aria-hidden="true"/>Finished · {history.length}</summary>
            <ul>{history.slice(0,limit).map(render)}</ul>
            {history.length>limit && <Button variant="ghost" size="sm" onClick={()=>setLimit(limit+20)}>Show older agents</Button>}
          </details>}
        </div>
      </>}
      <details className="agent-help" open={!rows.length}>
        <summary><ChevronRight size={14} aria-hidden="true"/>Run tasks in parallel</summary>
        <p>Start a Code message with <code>/parallel</code> and enter one task per line. Use <kbd>Shift</kbd> + <kbd>Enter</kbd> for a new line.</p>
        <pre><code>/parallel</code>{'\nFind the login form\nTrace session expiry'}</pre>
        <p>Explorers only read files. In Build mode, prefix a task with <code>editor:</code> for a separate Git worktree and a patch to review.</p>
      </details>
    </div>
  </aside>;
}
