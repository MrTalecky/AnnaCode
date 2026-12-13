import { useEffect, useState } from 'react';
import { Check, Square, X } from 'lucide-react';
import { Button } from './arc/button/button';
import { Subagent } from './thought-line';
import { toolLabel, type SubagentActivity } from '../activity-trace';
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
const money = (v?: number | null) => v == null ? '—' : '≈$' + v.toFixed(2);
const tokens = (v?: number | null) => v == null ? '—' : compact.format(v).toLowerCase();
function clock(ms: number) {
  const s = Math.max(0, Math.floor(ms / 1000));
  return Math.floor(s / 60) + ':' + String(s % 60).padStart(2, '0');
}

function Sprite({ index }: { index: number }) {
  return <svg className="agent-sprite" viewBox="0 0 16 16" shapeRendering="crispEdges" aria-hidden="true">
    <path fill="#ee9878" d="M3 5h10v2h2v3h-2v3h-1v2h-1v-2H9v2H8v-2H6v2H5v-2H3v-3H1V8h2z"/>
    <path fill="#372424" d="M5 7h1v1H5zM11 7h1v1h-1z"/>
    <g fill="currentColor">{[
      <path d="M2 5h1V3h2V2h5v1h2v2h2v1H2z"/>,
      <path d="M2 5h2V3h2V2h4v1h2v2h3v1H2z"/>,
      <path d="M3 5V2h3V1h4v1h3v3h-1v1H4V5z"/>,
      <path d="M2 5h2V3h1V2h2V1h2v1h2v1h1v2h2v1H2z"/>
    ][index]}</g>
    <path fill="white" opacity=".8" d={['M5 4h1v1H5zM8 3h1v1H8z','M7 2h1v3H7zM14 1h2v2h-2z','M3 2h10v3H3zM6 1h4v2H6z','M7 2h2v2H7zM3 5h10v1H3z'][index]}/>
  </svg>;
}

export function AgentProgress({rows,title,onOpen}:{rows:Row[];title:string;onOpen:()=>void}) {
  const [hidden, hide] = useState('');
  const current = rows.filter(r=>r.group===rows[0].group && r.liveTurn);
  if (!current.length || hidden===current[0].group) return null;
  const done = current.filter(r=>r.step.outcome==='complete' && !['failed','blocked'].includes(r.step.verification?.verdict ?? '')).length;
  const percent = Math.round(done/current.length*100);
  return <div className="agent-progress">
    <button onClick={onOpen} aria-label={'Open Agents · '+done+' of '+current.length+' successful'}>
      <strong>{title}</strong>
      <span className="agent-track"><i style={{width:percent+'%'}}/><b>{done}/{current.length}</b></span>
      <span>{percent}%</span><Sprite index={1}/>×{current.length}
    </button>
    <button aria-label="Hide agent progress" onClick={()=>hide(current[0].group)}><X size={15}/></button>
  </div>;
}

function Summary({row}:{row:Row}) {
  const {step,active,index}=row;
  const tools=step.steps.filter(s=>s.kind==='tool');
  const done=tools.filter(t=>t.finishedAt!==undefined).length;
  const verdict=step.verification?.verdict;
  const success=step.outcome==='complete' && (!verdict || verdict==='passed');
  const duration=active ? Date.now()-row.start : step.finishedAt===undefined ? undefined : step.finishedAt-step.at;
  const role=step.verification?'Verifier':step.editing?'Editor':step.agentId==='local-agent'?'Local':'Explorer';
  return <span className="agent-summary" data-tone={index}>
    <Sprite index={index}/>
    <span className="agent-info">
      <strong>{step.title}</strong>
      <span><b>{role}</b> {step.model}</span>
      <span className="agent-data"><span>{tools.length ? done+'/'+tools.length+' tools' : '—'}{active && !!tools.length && ' · '+toolLabel(tools[tools.length-1].name)}</span>
        <span>{step.contextPercent!=null && 'ctx '+step.contextPercent+'% · '}{tokens(step.tokens)} {money(step.cost)} {duration===undefined?'—':clock(duration)}</span>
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

export function AgentsPanel({ title, rows, session, turn, onClose, onReview }: {
  title: string; rows: Row[]; session: string; turn?: string; onClose: () => void; onReview: (id: string) => void;
}) {
  const running = rows.filter(row => row.active);
  const history = rows.filter(row => !row.active);
  const [collapsed, collapse] = useState(false);
  const sum = (field: 'tokens' | 'cost') => rows.length && rows.every(r=>r.step[field]!=null)
    ? rows.reduce((total,r)=>total+(r.step[field] ?? 0),0) : undefined;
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
      <Button variant="ghost" size="sm" aria-label="Close agents" onClick={onClose}><X size={16}/></Button>
    </header>
    <div className="agent-scroll">
      {!!rows.length && <>
        <h3 title={title}>{title}</h3>
        <div className="agent-stats">
          <span>Cost<strong>{money(sum('cost'))}</strong></span>
          <span>Tokens<strong>{tokens(sum('tokens'))}</strong></span>
          <span>Time<strong>{clock(elapsed)}</strong></span>
        </div>
        <Button size="sm" variant="ghost" aria-expanded={!collapsed} onClick={()=>collapse(!collapsed)}>{collapsed?'Expand':'Collapse'}</Button>
        <div hidden={collapsed}>
          {!!running.length && <><h4>Running · {running.length}</h4><ul aria-label="Running agents">{running.map(render)}</ul></>}
          {!!history.length && <details open className="agent-finished"><summary>Finished · {history.length}</summary>
            <ul>{history.slice(0,limit).map(render)}</ul>
            {history.length>limit && <Button variant="ghost" size="sm" onClick={()=>setLimit(limit+20)}>Show older agents</Button>}
          </details>}
        </div>
      </>}
      <details className="agent-help" open={!rows.length}>
        <summary>Run tasks in parallel</summary>
        <p>Start a Code message with <code>/parallel</code> and enter one task per line. Use Shift + Enter for a new line.</p>
        <pre>{'/parallel\nFind the login form\nTrace session expiry'}</pre>
        <p>Explorers only read files. In Build mode, prefix a task with <code>editor:</code> for a separate Git worktree and a patch to review.</p>
      </details>
    </div>
  </aside>;
}
