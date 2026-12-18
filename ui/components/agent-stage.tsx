import { Fragment, useEffect, useMemo, useState, type ReactNode } from 'react';
import { ChevronDown, Zap } from 'lucide-react';
import * as Menu from '@radix-ui/react-dropdown-menu';
import type { TraceEntry } from '../activity-trace';
import { groupStages, operational, stageLabel } from '../agent-stage';
import { TraceRussian } from '../chat-language';
import type { Entry } from '../sessions';
import { ChatContextChip } from './chat-context-chip';
import { TraceCollapsible, TraceCollapsibleContent, TraceCollapsibleTrigger } from './shadcn/trace';
import './agent-stage.css';

export function AgentLiveLine({ label, skill, location = 'transcript' }: {
  label: string; skill?: string; location?: 'transcript' | 'composer' | 'team';
}) {
  return <span className={'stage-live' + (location === 'composer' ? ' composer-agent-status' : location === 'team' ? ' agent-now' : '')}
    role="status" aria-atomic="true" aria-label={location === 'composer' ? 'Agent status' : undefined}
    data-live-turn-phase={location === 'transcript' ? true : undefined} title={label}>
    <span aria-hidden="true" className="anna-thinking"/>
    <span className="stage-live-label" key={label}>{label}</span>
    {skill && <ChatContextChip kind="skill" name={skill}/>}
  </span>;
}

function Stage({ title, children, request, metrics, outcome, live }: {
  title: string; children: () => ReactNode; request?: object; metrics?: ReactNode; outcome?: string;
  live?: { label: string; skill?: string };
}) {
  const [open, setOpen] = useState(false);
  useEffect(() => { if (request) setOpen(true); }, [request]);
  return <TraceCollapsible className={live ? 'finished-activity stage-wait' : 'finished-activity agent-stage'}
    open={open} onOpenChange={setOpen}>
    <TraceCollapsibleTrigger title={live?.label ?? title}
      aria-label={live ? [live.label, live.skill].filter(Boolean).join(' · ') : undefined}>
      {live ? <AgentLiveLine {...live}/> : <>
        <Zap size={14} aria-hidden="true"/>
        <span className="stage-title" data-outcome={outcome}>{title}</span>
      </>}
      {metrics}
    </TraceCollapsibleTrigger>
    <TraceCollapsibleContent>{open && children()}</TraceCollapsibleContent>
  </TraceCollapsible>;
}

export function AgentStages({ trace, entries, render, design, ru, label, skill, metrics, outcome, openRequest }: {
  trace?: TraceEntry; entries: Entry[]; render: (entry: Entry) => ReactNode; design: boolean; ru: boolean;
  label: string; skill?: string; metrics?: ReactNode; outcome?: ReactNode; openRequest?: object;
}) {
  const running = trace?.outcome === 'running';
  const single = trace && entries.filter(entry => entry.kind === 'trace').length === 1;
  // Historical turns can have multiple traces without matching message markers.
  // Keep the original order in one disclosure in that case.
  const stages = useMemo(() => single && trace ? groupStages(trace, entries) : [], [single, trace, entries]);
  const last = stages.findLast(stage => stage.steps.length);
  const extra = entries.filter(entry => entry.kind === 'thought' || entry.kind === 'tool');
  const simple = !last || !trace;
  const waiting = running && (simple || !trace.steps.some(operational)) ? { label, skill } : undefined;
  const activity = ru ? 'Действия' : 'Activity';
  return <div className="agent-stages">
    <TraceRussian.Provider value={ru}>
      {simple ? <Stage title={activity} request={openRequest} live={waiting} metrics={<>{metrics}{outcome}</>}>
        {() => entries.map(render)}
      </Stage> : stages.map(stage => {
        const { steps, after } = stage;
        const tail = stage === last;
        const title = steps.some(operational) ? stageLabel(steps, design, ru) : activity;
        return <Fragment key={steps[0]?.id ?? after[0].id}>
          {steps.length > 0 && <Stage title={title} request={openRequest} outcome={tail ? trace.outcome : undefined}
            live={tail ? waiting : undefined} metrics={tail && <>{metrics}{outcome}</>}>
            {() => <>{render(tail ? { ...trace, steps } : {
              ...trace, steps, duration: steps.at(-1)?.at ?? trace.duration, outcome: 'complete',
            })}{tail && extra.map(render)}</>}
          </Stage>}
          {after.map(render)}
        </Fragment>;
      })}
      {running && !waiting && <AgentLiveLine label={label} skill={skill}/>}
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
