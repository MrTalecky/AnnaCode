import { AgentLiveLine, AgentStages, DesignFollowUps } from './agent-stage';
import { operational, designLine, designTitle, stageStatus } from '../agent-stage';
import { chatCopy, chatStatus, TraceRussian } from '../chat-language';
import { useCopyFeedback } from './arc/lib/use-copy-feedback';
import { MissingFileCard } from './missing-file-card';
import { useLayoutEffect, useEffect, useId, useMemo, useRef, useState, type ReactNode } from 'react';
import { ListTree, ArrowDown, SquareArrowOutUpRight, Brain, CircleCheck, CircleX, CirclePause, FolderOpen } from 'lucide-react';
import { liveTurnPhase } from '../activity-phases';
import { folderName, type Entry, type LiveChat } from '../sessions';
import { rejectedDestination, fileAction, isEmptyReplyError, displayExtension, type TraceEntry, type TraceStep } from '../activity-trace';
import { ChatContextChip } from './chat-context-chip';
import { TurnChanges } from './turn-changes';
import type { SourceRange } from './highlighted-code';
import { MessageLink } from './markdown-reply';
import { Button } from './shadcn/button';
import { shouldShowCodeAudit } from '../code-audit';
import { TurnSources } from './turn-sources';

const tokenCount = new Intl.NumberFormat(undefined, { notation: 'compact', maximumFractionDigits: 1 });

function FileConflict({ path, draft, russian, journal }: {
  path: string; draft?: string; russian: boolean; journal: ReactNode;
}) {
  const { copy, state } = useCopyFeedback();
  return <section className="file-conflict">
    <strong role="status">{russian ? 'Файл изменился. Запись отклонена' : 'File changed. Save rejected'}</strong>
    <code dir="auto">{path}</code>
    <span>{russian ? 'Перед новым сохранением перечитайте файл и сравните изменения.'
      : 'Read the latest file and compare changes before saving again.'}</span>
    {draft !== undefined && <details>
      <summary>{russian ? 'Ваш черновик' : 'Your draft'}</summary>
      <pre>{draft}</pre>
      <Button variant="secondary" onClick={() => void copy(draft)}>
        {state === 'copied' ? (russian ? 'Скопировано' : 'Copied')
          : state === 'error' ? (russian ? 'Выделите текст вручную' : 'Select the text manually')
          : (russian ? 'Скопировать черновик' : 'Copy draft')}
      </Button>
    </details>}
    {journal}
  </section>;
}

function useTurnTime(running: boolean) {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    if (!running) return;
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, [running]);
  return now;
}

function turnClock(seconds: number, ru: boolean, code: boolean, exact?: number, estimate?: number) {
  const time = seconds >= (code ? 2 : 1)
    ? (seconds >= 60 ? Math.floor(seconds / 60) + (ru ? ' мин ' : 'm ') : '') + seconds % 60 + (ru ? ' с' : 's')
    : '';
  const count = exact ?? estimate;
  const tokens = code && count ? (exact == null ? '≈' : '') + tokenCount.format(count) + (ru ? ' ток.' : ' tokens') : '';
  return [time, tokens].filter(Boolean).join(' · ') || undefined;
}

function CodeStreamFooter({ trace, live, ru }: { trace: TraceEntry; live: LiveChat; ru: boolean }) {
  const seconds = Math.round((useTurnTime(true) - trace.startedAt) / 1000);
  const clock = turnClock(seconds, ru, true, trace.outputTokens, live.outputEstimate);
  return <div className="agent-stages code-stream-footer" data-code-stages>
    <AgentLiveLine clock={clock} label={ru ? 'Пишу ответ…' : 'Writing response…'}/>
  </div>;
}

function Activity({ prompt, russian, code, design, entries, render, onProjectLink, journalId, openRequest, live }: { prompt: string; russian: boolean; design?: boolean; live?: LiveChat; journalId: string; openRequest?: object; code?: boolean; entries: Entry[]; onProjectLink?: (path: string, range?: SourceRange) => void; render: (entry: Entry) => ReactNode }) {
  const trace = entries.findLast(entry => entry.kind === 'trace');
  const steps = useMemo(() => entries.flatMap(entry => entry.kind === 'trace' ? entry.steps : []), [entries]);
  const running = trace?.outcome === 'running';
  const review = steps.findLast(step => step.kind === 'subagent' && step.verification);
  const verdict = review?.kind === 'subagent' ? review.verification?.verdict : undefined;
  const lastChange = steps.findLastIndex(step => step.kind === 'tool' && step.status === 'succeeded'
    && ['replace_text', 'write_artifact'].includes(step.name));
  const check = steps.slice(lastChange + 1).findLast(step => step.kind === 'tool'
    && step.name === 'run_check' && step.status === 'succeeded' && step.result?.startsWith('exit status: 0'));
  const tests = check?.kind === 'tool' ? check.result?.match(/\b([1-9]\d*) passed\b/)?.[1] : undefined;

  const readSkills = useMemo(() => [...new Set(steps.flatMap(step => {
    if (step.kind !== 'tool' || step.name !== 'read_skill' || step.status !== 'succeeded') return [];
    const skill = displayExtension(step);
    return skill ? [skill.name] : [];
  }))], [steps]);
  const journal = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!openRequest) return;
    const frame = requestAnimationFrame(() => {
      const reduced = document.documentElement.dataset.motion === 'reduced' || matchMedia('(prefers-reduced-motion: reduce)').matches;
      journal.current?.querySelector<HTMLButtonElement>('.finished-activity > button')?.focus({ preventScroll: true });
      journal.current?.scrollIntoView({ block: 'start', behavior: reduced ? 'instant' : 'smooth' });
    });
    return () => cancelAnimationFrame(frame);
  }, [openRequest]);
  const now = useTurnTime(running);
  const rounds = trace?.steps.findLast(step => step.kind === 'model')?.round ?? 0;
  const seconds = Math.max(0, Math.round((trace?.duration ?? 0) / 1000));
  const elapsedSeconds = Math.max(0, Math.round((now - (trace?.startedAt ?? now)) / 1000));
  const clock = !design && running ? turnClock(elapsedSeconds, russian, !!code, trace.outputTokens, live?.outputEstimate) : undefined;
  const duration = seconds >= 60 ? `${Math.floor(seconds / 60)}m ${seconds % 60}s` : `${seconds}s`;
  const outcome = trace?.outcome;
  const settled = outcome === 'complete' || outcome === 'prepared';
  const failed = outcome === 'failed';
  const finishedLabel = outcome === 'paused' ? 'Ready to continue' : outcome === 'waiting' ? 'Waiting for your input' : failed ? 'Turn failed'
    : outcome === 'canceled' || outcome === 'interrupted' ? 'Work stopped'
    : settled && seconds > 0 ? `Worked for ${duration}` : settled ? 'Work complete' : 'Activity';
  const FinishedIcon = settled && verdict !== "failed" && verdict !== "blocked" ? CircleCheck : failed || verdict === "failed" ? CircleX : outcome ? CirclePause : Brain;
  const phase = liveTurnPhase(live ?? { status: '', permission: null }, running ? trace : undefined);
  const draft = design && running && !live?.permission ? live?.designActivity : undefined;
  const starting = code && !design && phase.thinking && !phase.skill && !steps.some(operational);
  const label = starting && elapsedSeconds < 2 ? (russian ? 'Запускаю AnnaCode…' : 'Starting AnnaCode…')
    : starting && elapsedSeconds < 4 ? (russian ? 'Жду ответ модели…' : 'Waiting for the model…')
    : starting && elapsedSeconds < 15 ? (russian ? 'Думаю…' : 'Thinking…')
    : draft ? designLine(draft, russian) : stageStatus(phase, running ? trace : undefined, !!design, russian, now);
  const metrics = <>
        {code && trace && (running || !verdict || trace.outputTokens != null) && <span className="code-turn-metrics">
          {trace.workspace && <span title={trace.workspace} aria-label={`Working directory: ${trace.workspace}`}>
            <FolderOpen size={13} aria-hidden="true" />{folderName(trace.workspace)}
          </span>}
          {rounds > 1 && <span title="Primary model requests, excluding subagents and summaries">×{rounds}</span>}
          {typeof trace.outputTokens === 'number' && <span title={trace.outputTokens.toLocaleString() + ' output tokens'}>
            <ArrowDown size={12} aria-hidden="true" />{tokenCount.format(trace.outputTokens)} {russian ? 'ток.' : 'tokens'}
          </span>}
        </span>}
  </>;
  const finished = <span className="agent-current-phase" key={finishedLabel} data-outcome={outcome}>
          <FinishedIcon size={15} aria-hidden="true" />{chatStatus(settled && verdict ? (verdict === 'passed' ? 'Independent review passed' : verdict === 'failed' ? 'Review found issues' : 'Review needs evidence') : finishedLabel, russian)}{settled && verdict === 'passed' && review?.kind === 'subagent' && review.verification?.evidence.includes('Successful command from the same workspace version') && tests && <small className="subtle"> · {tests} tests passed</small>}
        </span>;
  return <div className="turn-metadata" id={journalId} data-turn-journal={trace?.id} ref={journal}>
    <AgentStages code={code && !design} trace={trace} entries={entries} render={render} design={!!design} ru={russian}
      checking={!!phase.action && !phase.approval && live?.status !== 'Stopping'}
      draftTitle={draft && designTitle(draft.refining, russian)}
      answering={(!code || !!design || steps.some(operational)) && !!live?.streamingReply && live.status === 'Responding' && !draft && !phase.action && !phase.approval}
      clock={clock} label={label} skill={phase.skill} metrics={metrics}
      outcome={!running && (!design || !settled || verdict) && finished} openRequest={openRequest}/>
    {!running && readSkills.length > 0 && <div className="activity-skill-context" role="group" aria-label="Skills read during this turn">
      {readSkills.slice(0, 3).map(name => <ChatContextChip key={name} kind="skill" name={name} />)}
      {readSkills.length > 3 && <span className="subtle">+{readSkills.length - 3}</span>}
    </div>}
    {!running && steps.length > 0 && <TurnSources steps={steps} russian={russian}
      research={!code && !design && outcome === 'complete' ? { prompt, seconds } : undefined} onProjectLink={onProjectLink}/>}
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

function missingProjectFile(trace: TraceEntry) {
  const repeats = new Map<string, number>();
  const resolved = new Set<string>();
  const otherCalls: string[] = [];
  for (const step of trace.steps) {
    if (step.kind !== 'tool' || !step.status) continue;
    if (step.name !== 'read_file') {
      if (/search|find|glob|grep|shell|terminal|run_check/i.test(step.name)) otherCalls.push(step.input);
      continue;
    }
    const path = fileAction(step.name, step.input)?.path.replace(/^\.\//u, '');
    if (!path || path.startsWith('/') || /[:\\\x00-\x1f]/u.test(path) || path.split('/').some(part => !part || part === '..')) continue;
    const name = path.split('/').at(-1)!;
    if (step.status === 'succeeded') {
      resolved.add(name);
      repeats.delete(path);
    } else if (step.status === 'failed' && /No such file or directory \(os error 2\)$/u.test(step.result ?? '')) {
      repeats.set(path, (repeats.get(path) ?? 0) + 1);
    }
  }
  for (const [path, count] of repeats) {
    const name = path.split('/').at(-1)!;
    if (count >= 2 && !resolved.has(name) && !otherCalls.some(input => input.includes(name))) return { name, count };
  }
}

function skippedGoTest(output: string) {
  for (const line of output.split('\n')) {
    const name = line.match(/^\s*--- SKIP: (\S+)/)?.[1];
    if (name) return name;
    if (line.startsWith('{') && line.includes('"skip"')) {
      try {
        const event = JSON.parse(line);
        if (event.Action === 'skip' && typeof event.Test === 'string') return event.Test;
      } catch { /* Partial output is not evidence. */ }
    }
  }
}

export function TurnEntries({ design, onDesignDraft, revealAll, historyStart, deferHistory, code, entries, insights, onSearchFile, render, onProjectLink, onChanges, onContinue, onSwitchWorkspace, activeWorkspace, live }: { design?: boolean; onDesignDraft?: (prompt: string) => void; revealAll?: boolean; historyStart?: string; deferHistory?: boolean; live?: LiveChat; code?: boolean; insights?: boolean; onSearchFile?: (name: string) => Promise<string[]>; activeWorkspace?: string | null; onSwitchWorkspace?: (folder: string, draft: string) => void; entries: Entry[]; onChanges?: () => void; onContinue?: (text: string) => void; onProjectLink?: (path: string, range?: SourceRange) => void; render: (entry: Entry) => ReactNode }) {
  // Keep old turns off the resize path. Restoring scroll must reconstruct
  // the same slice before the parent applies its saved pixel offset.
  const [start, setStart] = useState(() => {
    if (revealAll || !deferHistory || entries.length < 48) return historyStart;
    let prompts = 0;
    for (let i = entries.length - 1; i > 0; i--) {
      if (entries[i].kind === 'user' && ++prompts === 8) return entries[i].id;
    }
  });
  const cut = !start || revealAll ? 0 : Math.max(0, entries.findIndex(entry => entry.id === start));
  if (start && !cut) setStart(undefined);
  const marker = useRef<HTMLSpanElement>(null);
  const position = useRef<{ element: HTMLElement; bottom: number } | undefined>(undefined);
  function showEarlier(limit: number) {
    const element = marker.current?.closest<HTMLElement>('.transcript');
    if (element) position.current = { element, bottom: element.scrollHeight - element.scrollTop };
    let next = Math.max(0, cut - limit);
    while (next > 0 && entries[next]?.kind !== 'user') next--;
    setStart(next ? entries[next].id : undefined);
  }
  useLayoutEffect(() => {
    const prior = position.current;
    if (prior) prior.element.scrollTop = prior.element.scrollHeight - prior.bottom;
    position.current = undefined;
    const element = marker.current?.closest<HTMLElement>('.transcript');
    if (!cut || !element) return;
    const reveal = () => showEarlier(Infinity);
    let last = element.scrollTop;
    const scroll = () => {
      const top = element.scrollTop;
      // A jump to the beginning (Home, keyboard focus or scrollIntoView)
      // must leave the paging button stationary and reachable.
      if (top > 0 && top < last && top < 96 && !position.current) showEarlier(24);
      last = top;
    };
    element.addEventListener('reveal-history', reveal);
    element.addEventListener('scroll', scroll, { passive: true });
    return () => {
      element.removeEventListener('reveal-history', reveal);
      element.removeEventListener('scroll', scroll);
    };
  }, [cut, entries]);
  const journalPrefix = useId();
  const [openRequest, setOpenRequest] = useState<{ id: string; running: boolean }>();
  const output: ReactNode[] = [];
  let turn: Entry[] = [];
  const lastRun = entries.findLast(entry => entry.kind === 'trace');
  const latestPrompt = entries.findLast(entry => entry.kind === 'user');
  const latestTrace = entries.findLast(entry => entry.kind === 'trace' && entry.outcome !== 'failed' && entry.outcome !== 'canceled');
  function flush() {
    if (!turn.length) return;
    const trace = turn.findLast(entry => entry.kind === 'trace');
    const running = trace?.outcome === 'running';
    const technicalNotes = new Set(turn.filter(entry => entry.kind === 'agent-message'
      && trace?.steps.some(step => step.kind === 'progress' && step.text === entry.text)));
    const updates = new Set(turn.filter(entry => !technicalNotes.has(entry)
      && (entry.kind === 'agent-message' || entry.kind === 'task-start')));
    const activities = turn.filter(entry => ['thought', 'trace', 'tool'].includes(entry.kind)
      || (trace && updates.has(entry)));
    const folded = new Set(activities);
    const steps = activities.flatMap(entry => entry.kind === 'trace' ? entry.steps : []);
    const prompt = turn[0]?.kind === 'user' ? turn[0].text : '';
    const journalId = `${journalPrefix}-${turn[0].id}`;
    const copy = chatCopy(turn);
    const russian = copy.lang === 'ru';
    const budgetNotice = trace?.outcome === 'paused' && trace.budgetPause ? turn.findLast(entry => entry.kind === 'agent') : undefined;
    const activity = activities.length > 0 && <Activity prompt={prompt} design={design} russian={russian} key={'activity-' + turn[0].id + (running ? '-live' : '-settled')} code={code}
      entries={activities} live={trace?.outcome === 'running' ? live : undefined} render={render} onProjectLink={onProjectLink} journalId={journalId}
      openRequest={openRequest?.id === journalId && openRequest.running === running ? openRequest : undefined}/>;

    const journalLink = <a className="turn-journal-link" href={`#${journalId}`} onClick={event => {
      event.preventDefault();
      setOpenRequest({ id: journalId, running });
    }}><ListTree size={14} aria-hidden="true"/>{copy.steps}</a>;

    function renderFailure(id: string, details?: string) {
      return <div key={id} className="turn-failure">
        {render({ id, kind: 'agent', text: unfinishedReply(prompt, steps, details) })}
        {activities.length > 0 && journalLink}
      </div>;
    }
    const audit = turn.findLast(entry => entry.kind === 'code-audit' && entry.status === 'complete');
    const changes = code && onProjectLink && trace && trace.outcome !== 'running' && <TurnChanges
      key={'changes-' + trace.id} steps={activities.flatMap(entry => entry.kind === 'trace' ? entry.steps : [])}
      evidence={audit?.status === 'complete' ? audit.report.changes : undefined} onOpenFile={onProjectLink} onChanges={onChanges}/>;
    let showedChanges = false;
    for (const entry of turn) {
      if (technicalNotes.has(entry)) continue;
      if (entry === budgetNotice && entry.kind === 'agent') {
        // The pause card replaces only the introductory notice. Keep verified
        // results, blockers and review findings in the conversation on resume.
        const details = entry.text.split(/\n\n/u).slice(1).join('\n\n').trim();
        if (details) output.push(<TraceRussian.Provider key={entry.id} value={russian}>
          {render({ ...entry, text: details })}
        </TraceRussian.Provider>);
        continue;
      }
      if (entry.kind === 'code-audit' && !shouldShowCodeAudit(steps, entry.status === 'complete' ? entry.report.changes?.file_count : 0)) continue;
      if (entry.kind === 'code-audit' && changes && !showedChanges) {
        output.push(changes);
        showedChanges = true;
      }
      if (entry.kind === 'error' && isEmptyReplyError(entry.text)) {
        output.push(renderFailure(entry.id, entry.text));
      } else if (entry.kind === 'workspace-switch') {
        if (onSwitchWorkspace && turn[0] === latestPrompt && entry.path !== activeWorkspace) {
          output.push(<div key={entry.id}>
            <Button variant="secondary" onClick={() => onSwitchWorkspace(entry.path, prompt)}>
              {russian ? 'Открыть этот репозиторий в Code' : 'Open this repository in Code'}
            </Button>
          </div>);
        }
      } else if (entry.kind === 'external-action') {
        const label = entry.issue
          ? russian ? `Открыть комментарий в ${entry.issue}` : `Open comment in ${entry.issue}`
          : russian ? 'Открыть результат действия' : 'Open action result';
        output.push(<div key={entry.id} className="turn-external-action" role="status">
          {entry.url ? <MessageLink href={entry.url}>
            <SquareArrowOutUpRight size={14} aria-hidden="true" />{label}
          </MessageLink> : <>
            <span>{russian ? 'Сервис подтвердил действие без ссылки.' : 'The service confirmed the action without a link.'}</span>
            {activities.length > 0 && journalLink}
          </>}
        </div>);
      } else if (!folded.has(entry)) output.push(<TraceRussian.Provider key={entry.id} value={russian}>{render(entry)}</TraceRussian.Provider>);
      else if (entry === activities[0]) output.push(activity);
    }
    if (code && !design && running && trace && live?.streamingReply && live.status === 'Responding' && steps.some(operational)) {
      const phase = liveTurnPhase(live, trace);
      if (!phase.action && !phase.approval)
        output.push(<CodeStreamFooter key={'stream-' + trace.id} trace={trace} live={live} ru={russian}/>);
    }
    let hasConflict = false;
    for (const step of steps) {
      if (step.kind !== 'tool' || step.name !== 'mcp_call' || step.status !== 'failed') continue;
      const path = rejectedDestination(step.result ?? '');
      if (!path) continue;
      hasConflict = true;
      output.push(<FileConflict key={'conflict-' + step.id} path={path} draft={step.rejectedDraft}
        russian={russian} journal={journalLink} />);
    }
    if ((trace?.outcome === 'paused' && !trace.budgetPause) || (code && trace?.outcome === 'interrupted')) {
      const label = russian ? 'Продолжить с этого места' : 'Continue from here';
      const confirmed = trace.steps.findLast(step => step.kind === 'tool' && step.status === 'succeeded');
      const lastCheck = trace.steps.findLast(step => step.kind === 'tool' && step.name === 'run_check');
      const skipped = lastCheck?.kind === 'tool' ? skippedGoTest(lastCheck.result ?? lastCheck.commandOutput ?? '') : undefined;
      const unknown = trace.steps.some(step => step.kind === 'tool' && step.status === 'outcome_unknown');
      output.push(<div key={'paused-' + trace.id} className="turn-resume-actions">
        {code && skipped && <small role="status">{russian ? 'Тест пропущен' : 'Test skipped'} · <code>{skipped}</code></small>}
        {code && !skipped && confirmed?.kind === 'tool' && <small>{russian ? 'Последний успешный шаг' : 'Last successful step'} · <code>{confirmed.name}</code></small>}
        {code && unknown && <small role="status">{russian ? 'Результат операции неизвестен. Проверьте его перед повтором.' : 'Operation outcome unknown. Check the destination before retrying.'}</small>}
        {journalLink}
        {trace === lastRun && (!latestPrompt || turn.includes(latestPrompt)) && onContinue && <Button variant="secondary" onClick={() => onContinue(label)}>{label}</Button>}
      </div>);
    }
    if (changes && !showedChanges) output.push(changes);
    const hasResult = hasConflict || turn.some(entry => ['artifact', 'browser-page', 'chat-card', 'error', 'decision', 'connector-suggestion', 'external-action'].includes(entry.kind)
      || entry.kind === 'agent' && entry.text.trim());
    if (trace?.outcome === 'complete' && !hasResult && trace.steps.some(step => step.kind === 'model')
      && !trace.steps.some(step => step.kind === 'steering')) {
      output.push(renderFailure('silent-' + trace.id));
    }
    const missing = insights && onSearchFile && trace?.outcome === 'complete' && trace === latestTrace && turn[0] === latestPrompt
      ? missingProjectFile(trace) : undefined;
    if (missing && onSearchFile) {
      output.push(<MissingFileCard key={trace!.id + activeWorkspace} {...missing} russian={russian}
        onSearch={onSearchFile} onOpen={onProjectLink} journalLink={journalLink} />);
    }
    if (design && onDesignDraft && trace === lastRun && trace?.outcome === 'complete' && turn[0] === latestPrompt
      && turn.some(entry => entry.kind === 'artifact' && /\.html?$/i.test(entry.file.path))
      && !turn.some(entry => entry.kind === 'error')) {
      output.push(<DesignFollowUps key={'next-' + trace.id} ru={russian} draft={onDesignDraft}/>);
    }
    turn = [];
  }
  if (cut) output.push(<span data-history-start={start} key="history-anchor" ref={marker}>
    <button className="history-earlier" type="button" onClick={() => showEarlier(160)}>{chatCopy(entries).lang === 'ru' ? 'Показать предыдущие сообщения' : 'Show earlier messages'}</button>
  </span>);
  for (const entry of cut ? entries.slice(cut) : entries) {
    if (entry.kind === 'user') flush();
    turn.push(entry);
  }
  flush();
  return output;
}
