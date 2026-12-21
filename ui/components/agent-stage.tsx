import { Fragment, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { ChevronDown, Terminal, Search, Wrench, Zap } from 'lucide-react';
import * as Menu from '@radix-ui/react-dropdown-menu';
import type { TraceEntry, TraceStep } from '../activity-trace';
import { codeDetails, groupStages, operational, stageLabel } from '../agent-stage';
import { TraceRussian } from '../chat-language';
import type { Entry } from '../sessions';
import { ChatContextChip } from './chat-context-chip';
import { TraceCollapsible, TraceCollapsibleContent, TraceCollapsibleTrigger } from './shadcn/trace';
import './agent-stage.css';

function RollingLabel({ label }: { label: string }) {
  const [lines, setLines] = useState<{ current: string; previous?: string }>({ current: label });
  if (label !== lines.current) setLines({ current: label, previous: lines.current });
  return <span className="ds-roll">
    {lines.previous && <span aria-hidden="true" key={'out-' + lines.previous}
      onAnimationEnd={() => setLines(current => current.current === label ? { current: label } : current)}>{lines.previous}</span>}
    <span key={label}>{label}</span>
  </span>;
}

export function AgentLiveLine({ label, skill, design, clock, location = 'transcript' }: {
  design?: boolean; clock?: string;
  label: string; skill?: string; location?: 'transcript' | 'composer' | 'team';
}) {
  return <span className={'stage-live' + (location === 'composer' ? ' composer-agent-status' : location === 'team' ? ' agent-now' : '')}
    role="status" aria-atomic="true" aria-label={location === 'composer' ? 'Agent status' : undefined}
    data-live-turn-phase={location === 'transcript' ? true : undefined} title={label}>
    <span aria-hidden="true" className="anna-thinking"/>
    {design ? <RollingLabel label={label}/> : <span className="stage-live-label" key={label}>{label}</span>}
    {clock && <span className="stage-clock" aria-hidden="true">{clock}</span>}
    {skill && <ChatContextChip kind="skill" name={skill}/>}
  </span>;
}

function Stage({ title, children, request, metrics, outcome, live, code, details, ru, inline, clock, previewSteps }: {
  code?: boolean; inline?: boolean; details?: ReturnType<typeof codeDetails>; ru?: boolean;
  title: string; children: () => ReactNode; request?: object; metrics?: ReactNode; outcome?: string;
  clock?: string; previewSteps?: TraceStep[];
  live?: { clock?: string; label: string; skill?: string; design?: boolean };
}) {
  const [open, setOpen] = useState(false);
  useEffect(() => { if (request) setOpen(true); }, [request]);
  const compact = code && !live;
  const showSummary = compact && (!outcome || ['complete', 'prepared', 'running'].includes(outcome));
  const preview = useRef<HTMLPreElement>(null);
  const showing = open && !!details?.output;
  useEffect(() => {
    const node = preview.current;
    const panel = node?.closest('[data-slot="trace-collapsible-content"]');
    const viewport = node?.closest('.transcript');
    if (!showing || !node || !panel || !viewport) return;
    // Wait for the disclosure to grow. Reveal the preview once, leaving the
    // reader in control if they scroll back while the command streams.
    const observer = new ResizeObserver(() => {
      const area = node.getBoundingClientRect();
      if (!area.height || panel.getBoundingClientRect().bottom + 1 < area.bottom) return;
      observer.disconnect();
      const delta = area.bottom + 12 - viewport.getBoundingClientRect().bottom;
      if (delta > 0) viewport.scrollTop += delta;
    });
    observer.observe(panel);
    return () => observer.disconnect();
  }, [showing]);
  const caption = details?.title ?? title;
  const output = details?.output;
  return <TraceCollapsible className={live ? 'finished-activity stage-wait' : 'finished-activity agent-stage'}
    open={open} onOpenChange={setOpen}>
    <TraceCollapsibleTrigger title={live?.label ?? [caption,details?.agent].filter(Boolean).join(' ')}
      data-code-stage={compact || undefined} data-live-turn-phase={inline || undefined}
      aria-label={live ? [live.label, live.skill].filter(Boolean).join(' · ') : undefined}>
      {live ? <AgentLiveLine {...live}/> : <>
        {!compact && <Zap size={14} aria-hidden="true"/>}
        <span className="stage-title" data-outcome={outcome}>{caption}{details?.agent && <> <u>{details.agent}</u></>}</span>
        {inline && clock && <span className="stage-clock" aria-hidden="true">{clock}</span>}
        {output && <span className="code-live-link">{open ? (ru ? 'Скрыть вывод' : 'Hide output') : (ru ? 'Открыть вывод' : 'View live output')}</span>}
      </>}
      {showSummary ? <span className="code-stage-meta">{metrics}</span> : metrics}
    </TraceCollapsibleTrigger>
    {!open && previewSteps && <div className="stage-preview">
      {previewSteps.map(step => {
        if (step.kind !== 'tool') return null;
        const Icon = step.name === 'run_check' ? Terminal : /search|list|load_tools/.test(step.name) ? Search : Wrench;
        return <span key={step.id}><Icon size={15} aria-hidden="true"/>{stageLabel([step], false, !!ru)}</span>;
      })}
    </div>}
    <TraceCollapsibleContent>{open && <>
      {output && <pre ref={preview} className="code-inline-output" tabIndex={0} aria-label={ru ? 'Вывод команды' : 'Live output'}>{output.split('\n').slice(-8).join('\n')}</pre>}
      {showSummary && <div className="code-stage-details">{metrics}</div>}
      {children()}
    </>}</TraceCollapsibleContent>
  </TraceCollapsible>;
}

export function AgentStages({ trace, entries, render, code, design, ru, label, skill, metrics, outcome, openRequest, draftTitle, answering, checking, clock }: {
  clock?: string; code?: boolean; checking?: boolean; draftTitle?: string; answering?: boolean;
  trace?: TraceEntry; entries: Entry[]; render: (entry: Entry) => ReactNode; design: boolean; ru: boolean;
  label: string; skill?: string; metrics?: ReactNode; outcome?: ReactNode; openRequest?: object;
}) {
  const running = trace?.outcome === 'running';
  const single = trace && entries.filter(entry => entry.kind === 'trace').length === 1;
  // Historical turns can have multiple traces without matching message markers.
  // Keep the original order in one disclosure in that case.
  const stages = useMemo(() => single && trace ? groupStages(trace, entries) : [], [single, trace, entries]);
  const last = stages.findLast(stage => stage.steps.length);
  const lastDetails = code && last ? codeDetails(last.steps, ru, running) : undefined;
  const inline = running && checking && !skill && !!lastDetails?.output;
  const extra = entries.filter(entry => entry.kind === 'thought' || entry.kind === 'tool');
  const simple = !last || !trace;
  const waiting = running && !draftTitle && !answering && (simple || !trace.steps.some(operational)) ? { label, skill, design, clock } : undefined;
  const activity = ru ? 'Действия' : 'Activity';
  return <div className="agent-stages" data-code-stages={code || undefined} data-chat-stages={!code && !design || undefined}>
    <TraceRussian.Provider value={ru}>
      {simple ? <Stage code={code} title={draftTitle ?? activity} request={openRequest} live={waiting} metrics={<>{metrics}{outcome}</>}>
        {() => entries.map(render)}
      </Stage> : stages.map(stage => {
        const { steps, after } = stage;
        const tail = stage === last;
        const title = tail && draftTitle ? draftTitle : steps.some(operational) ? stageLabel(steps, design, ru) : activity;
        return <Fragment key={steps[0]?.id ?? after[0].id}>
          {steps.length > 0 && <Stage title={title} code={code} ru={ru}
            previewSteps={running && tail && !code && !design && !waiting && !answering
              ? steps.filter(step => step.kind === 'tool' && step.status && operational(step)).slice(-2) : undefined}
            inline={tail && inline} clock={clock} details={tail ? lastDetails : code ? codeDetails(steps, ru, false) : undefined} request={openRequest} outcome={tail ? trace.outcome : undefined}
            live={tail ? waiting : undefined} metrics={tail && <>{metrics}{outcome}</>}>
            {() => <>{render(tail ? { ...trace, steps } : {
              ...trace, steps, duration: steps.at(-1)?.at ?? trace.duration, outcome: 'complete',
            })}{tail && extra.map(render)}</>}
          </Stage>}
          {after.map(render)}
        </Fragment>;
      })}
      {running && !waiting && !answering && !inline && <AgentLiveLine clock={clock} design={design} label={label} skill={skill}/>}
    </TraceRussian.Provider>
  </div>;
}

export function DesignFollowUps({ ru, draft }: { ru: boolean; draft: (prompt: string) => void }) {
  const options = ru ? ['Телефон', 'Планшет', 'Широкий экран'] : ['Phone', 'Tablet', 'Wide screen'];
  return <div className="design-next" role="group" aria-label={ru ? 'Продолжить работу' : 'Next steps'}>
    <button type="button" onClick={() => draft(ru ? 'Проверь контрастность текста и элементов управления в текущем дизайне.' : 'Check text and control contrast in the current design.')}>
      {ru ? 'Проверить контрастность' : 'Check contrast'}
    </button>
    <Menu.Root>
      <Menu.Trigger>{ru ? 'Адаптировать для…' : 'Adapt the layout for…'} <ChevronDown size={13}/></Menu.Trigger>
      <Menu.Portal><Menu.Content className="chat-context" sideOffset={5} align="start" onCloseAutoFocus={e => e.preventDefault()}>
        {options.map(option => <Menu.Item key={option} className="chat-context-item" onSelect={() => draft(ru
          ? 'Адаптируй текущий дизайн под формат «' + option + '». Сохрани стиль и контент.'
          : 'Adapt this layout for ' + option.toLowerCase() + ' displays. Preserve the style and content.')}>{option}</Menu.Item>)}
      </Menu.Content></Menu.Portal>
    </Menu.Root>
    <button type="button" onClick={() => draft(ru ? 'Создай отдельный вариант текущего дизайна в другой цветовой теме.' : 'Create a separate version of this design with an alternative color theme.')}>
      {ru ? 'Предложить другую тему' : 'Explore another color theme'}
    </button>
  </div>;
}
