import { useEffect, useMemo, useState, type CSSProperties, type ReactNode } from 'react';
import { ArrowDown, Brain, FileText, Globe, Paintbrush, PenLine, Terminal, Wrench } from 'lucide-react';
import { activityPhases, actionInProgress, thinkingLabel } from '../activity-phases';
import type { Entry } from '../sessions';
import { traceExtension } from '../activity-trace';
import { ChatContextChip } from './chat-context-chip';
import ThoughtLine from './react-bits/ThoughtLine';
import { TraceCollapsible, TraceCollapsibleTrigger, TraceCollapsibleContent } from './shadcn/trace';
import { Alert } from './arc/alert/alert';
import { TurnSources } from './turn-sources';

const tokenCount = new Intl.NumberFormat(undefined, { notation: 'compact', maximumFractionDigits: 1 });

function Activity({ code, entries, render }: { code?: boolean; entries: Entry[]; render: (entry: Entry) => ReactNode }) {
  const trace = entries.findLast(entry => entry.kind === 'trace');
  const steps = useMemo(() => entries.flatMap(entry => entry.kind === 'trace' ? entry.steps : []), [entries]);
  const running = trace?.outcome === 'running';
  const readSkills = useMemo(() => [...new Set(steps.flatMap(step => {
    if (step.kind !== 'tool' || step.name !== 'read_skill' || step.status !== 'succeeded') return [];
    const skill = traceExtension(step.name, step.input);
    return skill ? [skill.name] : [];
  }))], [steps]);
  const [open, setOpen] = useState(false);
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    if (!running) { setOpen(false); return; }
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, [running]);
  const duration = entries.reduce((sum, entry) => {
    if (entry.kind === 'thought' && !trace) return sum + entry.duration;
    if (entry.kind !== 'trace') return sum;
    return sum + activityPhases(entry).reduce((ms, phase) => phase.kind === 'reasoning'
      ? ms + Math.max(0, (phase.end ?? entry.duration) - phase.at) : ms, 0);
  }, 0);
  const writing = running && trace?.steps.at(-1)?.kind === 'text';
  const action = running && trace ? actionInProgress(trace.steps) : undefined;
  const label = writing ? 'Responding' : action?.icon === 'browser' ? 'Exploring…' : action?.live ?? thinkingLabel(now - (trace?.startedAt ?? now));
  const Icon = !action ? Brain : /Drawing/.test(label) ? Paintbrush : action.icon === 'browser' || action.icon === 'search' ? Globe
    : action.icon === 'terminal' ? Terminal : action.icon === 'read' ? FileText : Wrench;
  return <>
    <TraceCollapsible className="finished-activity" data-code-activity={code || undefined} open={open} onOpenChange={setOpen}>
      <TraceCollapsibleTrigger aria-label={running ? label : undefined}>{writing
        ? <><PenLine size={15} aria-hidden="true" />{label}</> : running
        ? <ThoughtLine working label={label} glyph={<Icon size={15}/>} color="var(--text-secondary)" collapsible={false} showTimer={false}
            style={{ '--tl-font': 'var(--text-sm)' } as CSSProperties}/>
        : <><Brain size={15} aria-hidden="true"/>{duration ? `Thought for ${Math.round(duration / 100) / 10}s` : 'Activity'}</>}
        {code && trace && <span className="code-turn-metrics">
          <span title="Elapsed time">{Math.max(0, Math.round((running ? now - trace.startedAt : trace.duration) / 1000))}s</span>
          {typeof trace.outputTokens === 'number' && <span title={trace.outputTokens.toLocaleString() + ' output tokens'}>
            <ArrowDown size={12} aria-hidden="true" />{tokenCount.format(trace.outputTokens)} tokens
          </span>}
        </span>}
      </TraceCollapsibleTrigger>
      <TraceCollapsibleContent>{open && entries.map(render)}</TraceCollapsibleContent>
    </TraceCollapsible>
    {!open && readSkills.length > 0 && <div className="activity-skill-context" role="group" aria-label="Skills read during this turn">
      {readSkills.slice(0, 3).map(name => <ChatContextChip key={name} kind="skill" name={name} />)}
      {readSkills.length > 3 && <span className="subtle">+{readSkills.length - 3}</span>}
    </div>}
    {!running && steps.length > 0 && <TurnSources steps={steps}/>}
  </>;
}

export function TurnEntries({ code, entries, render }: { code?: boolean; entries: Entry[]; render: (entry: Entry) => ReactNode }) {
  const output: ReactNode[] = [];
  let turn: Entry[] = [];
  function flush() {
    const activities = turn.filter(entry => ['thought', 'trace', 'tool', 'task-start'].includes(entry.kind));
    const folded = new Set(activities);
    for (const entry of turn) {
      if (!folded.has(entry)) output.push(render(entry));
      else if (entry === activities[0]) output.push(<Activity key={'activity-' + turn[0].id} code={code} entries={activities} render={render}/>);
    }
    const trace = activities.findLast(entry => entry.kind === 'trace');
    const hasResult = turn.some(entry => ['artifact', 'browser-page', 'chat-card', 'error', 'decision', 'connector-suggestion'].includes(entry.kind)
      || (entry.kind === 'agent' || entry.kind === 'agent-message') && entry.text.trim());
    if (trace?.outcome === 'complete' && !hasResult && trace.steps.some(step => step.kind === 'model')
      && !trace.steps.some(step => step.kind === 'steering')) {
      output.push(<Alert key={'silent-' + trace.id} className="turn-error" tone="warning" title="No reply was produced">
        Ask for a summary of the work so far.
      </Alert>);
    }
    turn = [];
  }
  for (const entry of entries) {
    if (entry.kind === 'user') flush();
    turn.push(entry);
  }
  flush();
  return output;
}
