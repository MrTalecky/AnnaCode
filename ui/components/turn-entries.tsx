import { useEffect, useId, useMemo, useRef, useState, type CSSProperties, type ReactNode } from 'react';
import { ArrowDown, BookOpen, Brain, CircleCheck, CircleX, CirclePause, FileText, Globe, Paintbrush, PenLine, Terminal, Wrench } from 'lucide-react';
import { actionInProgress, thinkingLabel } from '../activity-phases';
import type { Entry } from '../sessions';
import { fileAction, isEmptyReplyError, traceExtension, type TraceStep } from '../activity-trace';
import { ChatContextChip } from './chat-context-chip';
import ThoughtLine from './react-bits/ThoughtLine';
import { TraceCollapsible, TraceCollapsibleTrigger, TraceCollapsibleContent } from './shadcn/trace';
import { TurnChanges } from './turn-changes';
import { Button } from './shadcn/button';
import { TurnSources } from './turn-sources';

const tokenCount = new Intl.NumberFormat(undefined, { notation: 'compact', maximumFractionDigits: 1 });

function Activity({ code, entries, render, onProjectLink, journalId, openRequest, continuing }: { continuing?: string; journalId: string; openRequest?: object; code?: boolean; entries: Entry[]; onProjectLink?: (path: string) => void; render: (entry: Entry) => ReactNode }) {
  const trace = entries.findLast(entry => entry.kind === 'trace');
  const steps = useMemo(() => entries.flatMap(entry => entry.kind === 'trace' ? entry.steps : []), [entries]);
  const running = trace?.outcome === 'running';
  const readSkills = useMemo(() => [...new Set(steps.flatMap(step => {
    if (step.kind !== 'tool' || step.name !== 'read_skill' || step.status !== 'succeeded') return [];
    const skill = traceExtension(step.name, step.input);
    return skill ? [skill.name] : [];
  }))], [steps]);
  const [open, setOpen] = useState(false);
  const journal = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!openRequest) return;
    setOpen(true);
    journal.current?.scrollIntoView({ block: 'center' });
    journal.current?.querySelector('button')?.focus({ preventScroll: true });
  }, [openRequest]);
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    if (!running) return;
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, [running]);
  const seconds = Math.max(0, Math.round((trace?.duration ?? 0) / 1000));
  const duration = seconds >= 60 ? `${Math.floor(seconds / 60)}m ${seconds % 60}s` : `${seconds}s`;
  const outcome = trace?.outcome;
  const settled = outcome === 'complete' || outcome === 'prepared';
  const failed = outcome === 'failed';
  const finishedLabel = outcome === 'paused' ? 'Ready to continue' : outcome === 'waiting' ? 'Waiting for your input' : failed ? 'Turn failed'
    : outcome === 'canceled' || outcome === 'interrupted' ? 'Work stopped'
    : settled && seconds > 0 ? `Worked for ${duration}` : settled ? 'Work complete' : 'Activity';
  const FinishedIcon = settled ? CircleCheck : failed ? CircleX : outcome ? CirclePause : Brain;
  const writing = running && trace?.steps.at(-1)?.kind === 'text';
  const action = running && trace ? actionInProgress(trace.steps) : undefined;
  const label = writing ? 'Writing response…' : action?.live ?? continuing ?? thinkingLabel(now - (trace?.startedAt ?? now));
  const Icon = !action ? Brain : /Drawing/.test(label) ? Paintbrush : action.icon === 'browser' || action.icon === 'search' ? Globe
    : action.icon === 'docs' ? BookOpen : action.icon === 'edit' ? PenLine : action.icon === 'terminal' ? Terminal : action.icon === 'read' ? FileText : Wrench;
  return <div className="turn-metadata" id={journalId} ref={journal}>
    <TraceCollapsible className="finished-activity" data-code-activity={code || undefined} open={open} onOpenChange={setOpen}>
      <TraceCollapsibleTrigger aria-label={running ? label : undefined}>
        {running ? <span className="agent-current-phase" key={label}>
          {writing ? <><PenLine size={15} aria-hidden="true" />{label}</>
            : <ThoughtLine working label={label} glyph={<Icon size={15}/>} color="var(--text-secondary)" collapsible={false} showTimer={false}
                style={{ '--tl-font': 'var(--text-sm)' } as CSSProperties}/>}
        </span> : <span className="agent-current-phase" key={finishedLabel} data-outcome={outcome}>
          <FinishedIcon size={15} aria-hidden="true" />{finishedLabel}
        </span>}
        {code && trace && <span className="code-turn-metrics">
          {running && <span title="Elapsed time">{Math.max(0, Math.round((now - trace.startedAt) / 1000))}s</span>}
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
    {!running && steps.length > 0 && <TurnSources steps={steps} onProjectLink={onProjectLink}/>}
  </div>;
}

function unfinishedReply(prompt: string, steps: TraceStep[], details = '') {
  const russian = /[А-Яа-яЁё]/u.test(prompt);
  const completed = steps.filter(step => step.kind === 'tool').filter(step => step.status === 'succeeded');
  const failed = steps.filter(step => step.kind === 'tool').findLast(step => step.status === 'failed');
  const file = failed && (failed.fileAction ?? fileAction(failed.name, failed.input));
  const path = file?.path.replace(/[\[\]`\r\n]/gu, '').slice(0, 300);
  const outsideProject = failed?.name === 'read_file'
    && failed.result?.includes('The file resolves outside the workspace.');
  const edited = completed.some(step => step.name === 'replace_text' || step.name === 'write_artifact');
  const calledTools = details.endsWith('The retry requested tools instead of returning text.');
  const result = russian
    ? [calledTools ? 'Не получилось подвести итог: модель снова запросила инструменты.' : 'Модель не прислала итоговый ответ.',
      outsideProject && path ? `Путь «${path}» находится за пределами текущего проекта. Если он нужен для задачи, откройте соответствующую папку в Code или подключите её к проекту.`
        : path ? `Не удалось выполнить операцию по пути «${path}».` : '',
      edited ? 'Файлы уже менялись. Перед повтором посмотрите правки.' : '']
    : [calledTools ? 'The model requested more tools when asked for a final answer.' : 'The model didn’t send a final answer.',
      outsideProject && path ? `“${path}” is outside the current project. If the task needs it, open that folder in Code or link it to the project.`
        : path ? `The operation on “${path}” failed.` : '',
      edited ? 'Files were already changed. Review the changes before retrying.' : ''];
  return result.filter(Boolean).join('\n\n');
}

export function TurnEntries({ code, entries, render, onProjectLink, onChanges, onContinue }: { code?: boolean; entries: Entry[]; onChanges?: () => void; onContinue?: (text: string) => void; onProjectLink?: (path: string) => void; render: (entry: Entry) => ReactNode }) {
  const journalPrefix = useId();
  const [openRequest, setOpenRequest] = useState<{ id: string }>();
  const output: ReactNode[] = [];
  let turn: Entry[] = [];
  const latestTrace = entries.findLast(entry => entry.kind === 'trace' && entry.outcome !== 'failed' && entry.outcome !== 'canceled');
  function flush() {
    if (!turn.length) return;
    const activities = turn.filter(entry => ['thought', 'trace', 'tool', 'task-start'].includes(entry.kind));
    const folded = new Set(activities);
    const steps = activities.flatMap(entry => entry.kind === 'trace' ? entry.steps : []);
    const prompt = turn[0]?.kind === 'user' ? turn[0].text : '';
    const trace = activities.findLast(entry => entry.kind === 'trace');
    const journalId = `${journalPrefix}-${turn[0].id}`;
    const russian = /[А-Яа-яЁё]/u.test(prompt);
    const showLiveBelow = trace?.outcome === 'running' && turn.some(entry => entry.kind === 'agent-message');
    const activity = activities.length > 0 && <Activity key={'activity-' + turn[0].id} code={code}
      entries={activities} render={render} onProjectLink={onProjectLink} journalId={journalId}
      openRequest={openRequest?.id === journalId ? openRequest : undefined}
      continuing={showLiveBelow ? russian ? 'Продолжаю работу…' : 'Continuing the task…' : undefined}/>;

    function renderFailure(id: string, details?: string) {
      return <div key={id} className="turn-failure">
        {render({ id, kind: 'agent', text: unfinishedReply(prompt, steps, details) })}
        {activities.length > 0 && <a className="turn-journal-link" href={`#${journalId}`} onClick={event => {
          event.preventDefault();
          setOpenRequest({ id: journalId });
        }}>{/[А-Яа-яЁё]/u.test(prompt) ? 'Открыть журнал действий' : 'Open activity log'}</a>}
      </div>;
    }
    const audit = turn.findLast(entry => entry.kind === 'code-audit' && entry.status === 'complete');
    const changes = code && onProjectLink && trace && trace.outcome !== 'running' && <TurnChanges
      key={'changes-' + trace.id} steps={activities.flatMap(entry => entry.kind === 'trace' ? entry.steps : [])}
      evidence={audit?.status === 'complete' ? audit.report.changes : undefined} onOpenFile={onProjectLink} onChanges={onChanges}/>;
    let showedChanges = false;
    for (const entry of turn) {
      if (entry.kind === 'code-audit' && changes && !showedChanges) {
        output.push(changes);
        showedChanges = true;
      }
      if (entry.kind === 'error' && isEmptyReplyError(entry.text)) {
        output.push(renderFailure(entry.id, entry.text));
      } else if (entry.kind === 'agent-message') {
        output.push(<div key={entry.id} className="turn-interim">
          <div className="turn-interim-label">{russian ? 'Промежуточный итог' : 'Progress update'}</div>
          {render(entry)}
        </div>);
      } else if (!folded.has(entry)) output.push(render(entry));
      else if (!showLiveBelow && entry === activities[0]) output.push(activity);
    }
    if (trace?.outcome === 'paused') {
      const label = russian ? 'Продолжить с этого места' : 'Continue from here';
      output.push(<div key={'paused-' + trace.id} className="turn-resume-actions">
        <a className="turn-journal-link" href={`#${journalId}`} onClick={event => {
          event.preventDefault();
          setOpenRequest({ id: journalId });
        }}>{russian ? 'Открыть журнал действий' : 'Open activity log'}</a>
        {trace === latestTrace && onContinue && <Button variant="secondary" onClick={() => onContinue(label)}>{label}</Button>}
      </div>);
    }
    if (showLiveBelow) output.push(activity);
    if (changes && !showedChanges) output.push(changes);
    const hasResult = turn.some(entry => ['artifact', 'browser-page', 'chat-card', 'error', 'decision', 'connector-suggestion'].includes(entry.kind)
      || (entry.kind === 'agent' || entry.kind === 'agent-message') && entry.text.trim());
    if (trace?.outcome === 'complete' && !hasResult && trace.steps.some(step => step.kind === 'model')
      && !trace.steps.some(step => step.kind === 'steering')) {
      output.push(renderFailure('silent-' + trace.id));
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
