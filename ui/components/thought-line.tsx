import { useContext } from 'react';
import { chatStatus, TraceRussian } from '../chat-language';
import { Trace, TraceCollapsible, TraceCollapsibleTrigger, TraceCollapsibleContent } from "./shadcn/trace";
import { Marker, MarkerContent } from "./shadcn/marker";
import ReasoningStatus from './react-bits/ThoughtLine';
import { Activity, BookOpen, Brain, Camera, ChevronRight, FileText, GitCompareArrows, Globe, Layers, Monitor, MonitorPlay, Pencil, ScanSearch, Search, Sparkles, Terminal } from 'lucide-react';
import { useEffect, useState } from 'react';
import { fileAction, loadedSchemaNames, toolLabel, toolStatus, displayExtension, type BrowserScenarioActivity, type ScenarioAttempt, type SubagentActivity, type TraceEntry, type TraceStep } from '../activity-trace';
import { actionInProgress, actionSummary, activityPhases, thinkingLabel } from '../activity-phases';
import { outputLabels } from '../sessions';
import { saveProjectScenario, type Artifact } from '../desktop';
import { MarkdownReply, MessageLink } from './markdown-reply';
import { ChatContextChip } from './chat-context-chip';

function formatDuration(ms: number) {
  const seconds = Math.max(0, Math.floor(ms / 1000));
  if (seconds < 1) return 'less than 1s';
  if (seconds < 60) return `${seconds}s`;
  return `${Math.floor(seconds / 60)}m ${seconds % 60}s`;
}

function currentWeatherEvidence(result: string | undefined) {
  if (!result) return null;
  try {
    const data = JSON.parse(result);
    if (data.status !== 'current' || typeof data.temperature !== 'number'
      || (data.unit !== '°C' && data.unit !== '°F') || typeof data.place?.name !== 'string'
      || typeof data.local_time !== 'string' || typeof data.timezone !== 'string') return null;
    const source = new URL(data.source?.url);
    if (source.origin !== 'https://api.open-meteo.com' || source.pathname !== '/v1/forecast') return null;
    const place = [data.place.name, data.place.country].filter(part => typeof part === 'string').join(', ');
    return <div aria-label="Current weather evidence">
      <p className="scenario-step-detail">{place} · {data.temperature} {data.unit}</p>
      <p className="scenario-step-detail">Local data time · {data.local_time.replace('T', ' ')} · {data.timezone}</p>
      <MarkdownReply text={'[Open-Meteo](' + source.href + ')'} />
    </div>;
  } catch {
    return null;
  }
}

function publicSource(value: unknown) {
  if (typeof value !== 'string') return;
  try {
    const url = new URL(value);
    if (url.protocol === 'https:' && !url.username && !url.password) return url;
  } catch {
    return;
  }
}

function webEvidence(name: string, result: string | undefined) {
  if (!result || (name !== 'web_search' && name !== 'web_read')) return null;
  try {
    const data = JSON.parse(result);
    if (name === 'web_search') {
      if (typeof data.provider !== 'string' || !Array.isArray(data.results)) return null;
      const hits: ({ url?: unknown; title?: unknown; snippets?: unknown } | null)[] = data.results;
      const matches = hits.flatMap(hit => {
        const url = publicSource(hit?.url);
        if (!url || typeof hit?.title !== 'string') return [];
        const excerpt = Array.isArray(hit.snippets) && typeof hit.snippets[0] === 'string' ? hit.snippets[0] : '';
        return [{ url, title: hit.title, excerpt }];
      });
      return <div aria-label="Public search results">
        {typeof data.query === 'string' && <p className="scenario-step-detail">{data.query}</p>}
        {matches.length ? <ol className="trace-sources">{matches.map(({ url, title, excerpt }) => <li key={url.href}>
          <MessageLink href={url.href}>{title}</MessageLink> <small>{url.hostname}</small>
          {excerpt && <p>{excerpt}</p>}
        </li>)}</ol> : <p className="scenario-step-detail">No public pages found.</p>}
      </div>;
    }
    const url = publicSource(data.url);
    if (!url || typeof data.content !== 'string') return null;
    return <div aria-label="Public page evidence">
      <MessageLink href={url.href}>{url.hostname}{url.pathname === '/' ? '' : url.pathname}</MessageLink>
      {data.truncated === true && <p className="scenario-step-detail">Page excerpt</p>}
      <pre>{data.content}</pre>
    </div>;
  } catch {
    return null;
  }
}

export function ThoughtLine({ duration }: { duration: number }) {
  return <div className="thought-line">
    <Sparkles size={16} aria-hidden="true" />
    <span className="thought-label">Thought for {formatDuration(duration)}</span>
  </div>;
}

export function Subagent({ step, running, onReview, elapsed, summary }: {
  summary?: React.ReactNode;
  elapsed?: number;
  step: SubagentActivity; running: boolean; onReview?: (id: string) => void;
}) {
  const live = running && step.outcome === 'running';
  const { verification } = step;
  const verdictLabels = { passed: 'Passed', failed: 'Failed', blocked: 'Blocked' };
  const label = verification?.verdict ? verdictLabels[verification.verdict] : step.outcome === 'complete' ? 'Finished' : step.outcome === 'failed' ? 'Error'
    : step.outcome === 'canceled' ? 'Stopped' : live ? 'Running' : 'Interrupted';
  const { reviewId } = step;
  const Icon = step.editing ? GitCompareArrows : ScanSearch;
  const tools = step.steps.filter(event => event.kind === 'tool').length;
  return <details className="tool-row trace-subagent">
    <summary>{summary ?? <><ChevronRight size={14} className="disclosure" aria-hidden="true" />
      <Icon size={15} aria-hidden="true" /><span className="trace-tool-name">{step.title}</span>
      <span className="trace-state" data-state={label}>{label}</span>
      <span className="trace-time">{elapsed !== undefined ? formatDuration(elapsed) : step.finishedAt === undefined ? `+${(step.at / 1000).toFixed(1)}s` : formatDuration(step.finishedAt - step.at)}</span></>}
    </summary>
    <div className="trace-tool-body">
      <small className="trace-call-id">{verification ? `Verifier · read-only · ${verification.historyMessages} history messages` : step.agentId === 'local-agent' ? 'Local agent' : step.editing ? 'Editor · Git worktree' : 'Explorer · read-only'} · {tools} {tools === 1 ? 'tool call' : 'tool calls'}</small>
      {reviewId && onReview && <button className="trace-review-link" type="button" onClick={() => onReview(reviewId)}>
        <GitCompareArrows size={14} aria-hidden="true" />Review patch
      </button>}
      <strong>{verification ? 'Original task' : 'Delegated task'}</strong><pre>{step.task}</pre>
      {verification && <>
        <strong>Candidate result</strong><pre>{verification.candidate || '(No text candidate)'}</pre>
        {verification.evidence.length > 0 && <><strong>Evidence available</strong><pre>{verification.evidence.join('\n')}</pre></>}
        {verification.workspaceVersion && <><strong>Verified workspace version</strong><pre>{verification.workspaceVersion}</pre></>}
      </>}
      {step.steps.length > 0 && <ol className="trace-steps" aria-label={`${step.title} activity`}>
        {step.steps.map(event => <li key={event.id}><Step step={event} running={live} nested /></li>)}
      </ol>}
      {step.result !== undefined && <><strong>{verification ? 'Verdict' : step.outcome === 'complete' ? 'Report to the parent' : 'Result'}</strong><pre>{step.result}</pre></>}
    </div>
  </details>;
}

function scenarioVerdict(attempt: ScenarioAttempt, active: boolean) {
  return attempt.finished ? attempt.finished.passed ? 'Passed' : 'Failed' : active ? 'Running' : 'Interrupted';
}

function ScenarioAttemptDetails({ attempt, project, active, onPreview }: {
  attempt: ScenarioAttempt; project: string; active: boolean; onPreview?: (file: Artifact) => void;
}) {
  return <>
    {!!attempt.changes?.length && <div className="scenario-changes" aria-label="Applied code changes">
      {attempt.changes.map((change, index) => <details className="scenario-change" key={index}>
        <summary><code>{change.path}</code></summary>
        <div className="scenario-change-code">
          <div><small>Before</small><pre className="scenario-before">{change.before || '(empty)'}</pre></div>
          <div><small>After</small><pre className="scenario-after">{change.after || '(empty)'}</pre></div>
        </div>
      </details>)}
    </div>}
    {attempt.finished?.error && <p className="scenario-error">{attempt.finished.error}</p>}
    <ol className="scenario-steps" aria-label="Browser scenario steps">
      {attempt.steps.map((item, index) => {
        const status = item.result ? item.result.passed ? 'Passed' : 'Failed'
          : item.started ? active ? 'Running' : 'Interrupted' : active ? 'Pending' : 'Skipped';
        const path = item.result?.screenshot;
        return <li key={index}>
          <div className="scenario-step-title">
            <span>{item.label}</span>
            <span className="trace-state" data-state={status}
              title={item.result ? `${(item.result.duration_ms / 1000).toFixed(2)}s` : undefined}>{status}</span>
          </div>
          {item.result?.detail && <p className="scenario-step-detail">{item.result.detail}</p>}
          {item.result?.screenshot_error && <p className="scenario-error">{item.result.screenshot_error}</p>}
          {path && onPreview && <button className="trace-review-link" type="button" aria-label={`View screenshot for ${item.label}`}
            onClick={() => onPreview({ project, path })}>
            <Camera size={14} aria-hidden="true" /> View screenshot
          </button>}
        </li>;
      })}
    </ol>
    {attempt.visualReview && <div className="scenario-visual-review">
      <small>Screenshot review</small>
      <p className="scenario-step-detail">{attempt.visualReview}</p>
    </div>}
  </>;
}

function BrowserScenario({ step, running, onPreview, onScenarioSaved }: {
  step: BrowserScenarioActivity; running: boolean; onPreview?: (file: Artifact) => void;
  onScenarioSaved?: (source: string) => void;
}) {
  const [saved, setSaved] = useState(false);
  const [saving, setSaving] = useState(false);
  const [saveError, setSaveError] = useState('');
  async function save() {
    if (!step.source || saved || step.saved || saving) return;
    setSaving(true);
    setSaveError('');
    try {
      await saveProjectScenario(step.project, step.source);
      setSaved(true);
      onScenarioSaved?.(step.source);
    } catch (issue) {
      setSaveError(String(issue));
    } finally { setSaving(false); }
  }
  const attempts = [step, ...(step.retries ?? [])];
  const latest = attempts[attempts.length - 1];
  const active = running && !latest.finished;
  const verdict = scenarioVerdict(latest, active);
  const passed = latest.steps.filter(item => item.result?.passed).length;
  return <details className="tool-row trace-scenario">
    <summary>
      <ChevronRight className="disclosure" size={14} aria-hidden="true" />
      <MonitorPlay size={15} aria-hidden="true" />
      <span className="trace-tool-name">{step.title}</span>
      <span className="trace-state" data-state={verdict}>{verdict}</span>
      <span className="trace-time">{attempts.length === 1 ? `${passed}/${latest.steps.length} passed` : `${attempts.length} attempts`}</span>
    </summary>
    <div className="trace-tool-body">
      <div className="trace-scenario-toolbar">
        <small className="trace-call-id">{step.viewport === 'mobile' ? 'Mobile · 390 × 844' : 'Desktop · 1365 × 900'}</small>
        {(saved || step.saved) ? <small>Saved in project</small> : step.source && <button className="trace-review-link"
          type="button" disabled={saving} onClick={() => void save()}>{saving ? 'Saving…' : 'Save scenario'}</button>}
      </div>
      {(saveError || step.recordingError) && <p className="scenario-error" role="status">{saveError || step.recordingError}</p>}
      {attempts.length === 1
        ? <ScenarioAttemptDetails attempt={latest} active={active} project={step.project} onPreview={onPreview} />
        : attempts.map((attempt, index) => {
          const current = index === attempts.length - 1;
          const status = scenarioVerdict(attempt, current && active);
          return <details className="scenario-attempt" open={current} key={index}>
            <summary><span>Attempt {index + 1}</span><span className="trace-state" data-state={status}>{status}</span></summary>
            <ScenarioAttemptDetails attempt={attempt} active={current && active} project={step.project} onPreview={onPreview} />
          </details>;
        })}
    </div>
  </details>;
}

function Step({ step, running, nested = false, onReview, onPreview, onScenarioSaved }: {
  step: TraceStep; running: boolean; nested?: boolean; onReview?: (id: string) => void; onPreview?: (file: Artifact) => void;
  onScenarioSaved?: (source: string) => void;
}) {
  const russian = useContext(TraceRussian);
  if (step.kind === 'browser-scenario') return <BrowserScenario step={step} running={running} onPreview={onPreview} onScenarioSaved={onScenarioSaved} />;
  if (step.kind === 'subagent') return <Subagent step={step} running={running} onReview={onReview} />;
  const time = <span className="trace-time" title={nested ? 'Time since the subagent started' : 'Time since the start of this turn'}>+{(step.at / 1000).toFixed(1)}s</span>;
  if (step.kind === 'artifact-check') {
    const state = { passed: 'Passed', failed: 'Failed', blocked: 'Blocked' }[step.status];
    const method = { read_back: 'Readback and byte comparison', parse_json: 'JSON parsing', parse_docx: 'Word document parsing', parse_pdf: 'Reopened PDF', parse_xlsx: 'Reopened Excel workbook', parse_pptx: 'Reopened PowerPoint slides', reopen_document: 'Reopened document and compared sections' }[step.method];
    return <div aria-label="Artifact verification">
      <div className="trace-event">
        <span>File check · {step.path}</span><span className="trace-state" data-state={state}>{state}</span>{time}
      </div>
      <p className="scenario-step-detail">{method}{step.error && ` · ${step.error}`}</p>
    </div>;
  }
  if (step.kind === 'web-search-attempt') {
    const { provider, status, detail, fallback, skipped } = step.attempt;
    const state = skipped ? 'Skipped' : toolStatus(undefined, 'Interrupted', status);
    return <div aria-label="Web search attempt">
      <div className="trace-event">
        <span>{provider}{fallback && ' · Backup search'}</span><span className="trace-state" data-state={state}>{state}</span>{time}
      </div>
      <p className="scenario-step-detail">{detail}</p>
    </div>;
  }
  if (step.kind === 'web-citations') {
    const verdict = step.issue ? 'Needs revision' : 'Passages checked';
    return <details className="trace-tool tool-row" aria-label="Web citation check">
      <summary><ChevronRight size={14} className="disclosure" aria-hidden="true" />
        <span className="trace-tool-name">Web citations</span>
        <span className="trace-state" data-state={step.issue ? 'Failed' : 'Passed'}>{verdict}</span>{time}
      </summary>
      <div className="trace-tool-body">
        {step.issue ? <p className="scenario-step-detail">{step.issue}</p> :
          <ol className="trace-sources">{step.citations.map(({ marker, claim, excerpt, url, host }, index) => <li key={index}>
            <MessageLink href={publicSource(url)?.href}>{host} · {marker}</MessageLink>
            <p>{claim}</p>
            <blockquote className="trace-citation-excerpt">{excerpt}</blockquote>
          </li>)}</ol>}
      </div>
    </details>;
  }
  if (step.kind === 'source-route') {
    const { source, operation, capability, label, access, reason } = step.decision;
    const channel = capability ? { connector: 'Connector', web: 'Web', browser: 'Browser', native_app: 'Desktop app' }[capability] : 'Source route';
    const sourceLabel = { user_data: 'User data', public_web: 'Public web', project_preview: 'Project preview', native_app: 'App window' }[source];
    const operationLabel = { search: 'Search', read: 'Read', write: 'Write', render: 'Render', sign_in: 'Sign in', interact: 'Interact', weather: 'Current weather' }[operation];
    const accessLabel = { available: 'Available', approval_required: 'Approval required', permission_pending: 'Awaiting approval',
      permission_denied: 'Declined', unavailable: 'Unavailable', outcome_unknown: 'Outcome unknown' }[access];
    return <div aria-label="Source routing decision">
      <div className="trace-event">
        <span>{channel}{label && ' · ' + label}</span><span className="trace-state" data-state={accessLabel}>{accessLabel}</span>{time}
      </div>
      <p className="scenario-step-detail">{sourceLabel} · {operationLabel}. {reason}</p>
    </div>;
  }
  if (step.kind === 'workspace-inspection') {
    const { paths, incomplete } = step;
    return <div className="workspace-inspection-step">
      <div className="trace-event"><span>{paths === null ? (running ? 'Finding project documentation…' : 'Documentation search interrupted')
        : paths.length ? 'Documentation found' : 'No documentation matches in the attached folder'}</span>{time}</div>
      {paths && paths.length > 0 && <p className="scenario-step-detail">{paths.map(path => <code key={path}>{path}</code>)}</p>}
      {incomplete && <p className="scenario-step-detail">Search returned partial results.</p>}
    </div>;
  }
  if (step.kind === 'context') {
    const { result } = step;
    if (result && 'summary' in result) return <details className="trace-context tool-row trace-tool">
      <summary>
        <ChevronRight className="disclosure" size={14} aria-hidden="true" />
        <span>Context compacted</span>{time}
      </summary>
      <div className="trace-tool-body">
        <small>{result.messages} {result.messages === 1 ? 'message' : 'messages'} summarized · estimated {result.before.toLocaleString()} → {result.after.toLocaleString()} tokens</small>
        <pre>{result.summary}</pre>
      </div>
    </details>;
    return <div className="trace-event">
      <span>{result ? 'Context compaction skipped' : running ? 'Compacting context…' : 'Context compaction interrupted'}</span>
      {result && <span className="trace-state">{result.error}</span>}{time}
    </div>;
  }
  if (step.kind === 'preview-draft') return <details className="trace-tool tool-row">
    <summary><ChevronRight size={14} className="disclosure" aria-hidden="true" />
      <span className="trace-tool-name">Website HTML</span>
      {step.error && <span className="trace-state" data-state="Failed">Preview unavailable</span>}{time}
    </summary>
    <div className="trace-tool-body">{step.error && <p>{step.error}</p>}<pre>{step.source}</pre></div>
  </details>;
  if (step.kind === 'reasoning') return <div className="trace-reasoning">
    <div className="trace-event"><span>Model reasoning</span>{time}</div>
    <p>{step.text}</p>
  </div>;
  if (step.kind === 'tool') {
    const status = toolStatus(step.result, running ? 'Running' : 'Interrupted', step.status);
    const file = step.fileAction ?? fileAction(step.name, step.input);
    const schemes = step.name === 'load_tools' ? loadedSchemaNames(step.result) : [];
    const title = [toolLabel(step.name), ...schemes].join(' · ');
    const extension = displayExtension(step);
    const evidence = step.name === 'current_weather'
      ? currentWeatherEvidence(step.result)
      : webEvidence(step.name, step.result);
    return <details className="tool-row trace-tool" data-file-action={file ? true : undefined}>
      <summary><ChevronRight size={14} className="disclosure" aria-hidden="true" />
        <span className="trace-tool-name">{title}</span>
        {extension && <ChatContextChip {...extension} />}
        {file && <><span className="trace-file-verb">{file.verb}</span><code className="trace-file-path" title={file.path}>{file.path}</code>
          {status === 'Finished' && !!file.lineDelta && <span className="trace-line-delta" data-added={file.lineDelta > 0 || undefined}
            title="Net change in line count">{file.lineDelta > 0 ? '+' : '−'}{Math.abs(file.lineDelta)}</span>}
        </>}
        <span className="trace-state" data-state={status}>{status}</span>{time}
      </summary>
      <div className="trace-tool-body">
        <small className="trace-call-id"><code>{step.name}</code>{step.callId && <> · <code>{step.callId}</code></>}</small>
        {step.timing && <small className="trace-check-times">{[
          [russian ? 'Снимок до' : 'Snapshot before', step.timing.before_ms],
          [russian ? 'Разрешение' : 'Approval', step.timing.approval_ms],
          [russian ? 'Команда' : 'Command', step.timing.command_ms],
          [russian ? 'Снимок после' : 'Snapshot after', step.timing.after_ms],
        ].filter(([, ms]) => typeof ms === 'number').map(([label, ms]) =>
          label + ' ' + ms + (russian ? ' мс' : ' ms')).join(' · ')}</small>}
        <strong>Arguments</strong><pre>{step.input}</pre>
        {step.commandOutput && <><strong>{step.result === undefined ? 'Live command output' : 'Output before stop'}</strong><pre>{step.commandOutput}</pre></>}
        {step.result !== undefined && <><strong>Result{step.finishedAt === undefined ? '' : ` · ${formatDuration(step.finishedAt - step.at)}`}</strong>{evidence ?? <pre>{step.result}</pre>}</>}
      </div>
    </details>;
  }
  if (step.kind === 'progress') return <div className="trace-event"><span>{step.text}</span>{time}</div>;
  if (step.kind === 'task-start') return <div>
    <div className="trace-event"><span>{step.mode === 'prepare_only' ? 'Preparation started' : 'Task started'}</span>{time}</div>
    {step.reason && <p className="scenario-step-detail">{step.reason}</p>}
    {step.assumption && <p className="scenario-step-detail"><strong>Assumption</strong> · {step.assumption}</p>}
    {step.stopBefore && <p className="scenario-step-detail"><strong>Stops before</strong> · {step.stopBefore}</p>}
  </div>;
  const label = step.kind === 'user-message' ? 'Message delivered'
    : step.kind === 'output-selected' ? `Composer output sent to model · ${outputLabels[step.output]}`
    : step.kind === 'model' ? `Model request ${step.round}`
    : step.kind === 'text' ? 'Response started'
    : step.kind === 'steering' ? 'Follow-up delivered'
    : step.kind === 'question' ? 'Asked for your input'
    : step.title;
  const approval = step.kind === 'approval' ? step.allowed === undefined
    ? (running ? 'Awaiting approval' : 'Interrupted') : step.allowed ? 'Approved' : 'Declined' : undefined;
  return <div className="trace-event">
    <span>{label}</span>{approval && <span className="trace-state" data-state={approval}>{approval}</span>}{time}
  </div>;
}

const actionIcons = {
  docs: BookOpen, read: FileText, edit: Pencil, terminal: Terminal, browser: Globe, search: Search, integration: Monitor, tool: Activity };
const outcomes = { paused: 'Ready to continue', prepared: 'Preparation complete', waiting: 'Paused for input', canceled: 'Stopped', failed: 'Turn failed', interrupted: 'Interrupted' };

function systemStatus(status?: string) {
  switch (status) {
    case 'Awaiting approval': return 'Awaiting approval';
    case 'Declined': return 'Access declined';
    case 'Stopping': return 'Stopping…';
    case 'Could not stop': return 'Could not stop';
  }
}

export function ThoughtTrace({ code, trace, status, onReview, onPreview, onScenarioSaved }: {
  code?: boolean; trace: TraceEntry; status?: string; onReview?: (id: string) => void; onPreview?: (file: Artifact) => void;
  onScenarioSaved?: (source: string) => void;
}) {
  const running = trace.outcome === 'running';
  const [elapsed, setElapsed] = useState(0);
  useEffect(() => {
    if (!running) return;
    const tick = () => setElapsed(Math.max(0, Date.now() - trace.startedAt));
    tick();
    const timer = window.setInterval(tick, 1000);
    return () => window.clearInterval(timer);
  }, [running, trace.startedAt]);

  const phases = activityPhases(trace);
  const latest = phases.at(-1);
  const activeAction = running && latest?.kind === 'actions' && latest.end === undefined
    ? actionInProgress(latest.steps) : undefined;
  const notice = running ? systemStatus(status) : undefined;
  const thinking = running && status === 'Thinking' && latest?.kind === 'reasoning' && latest.end === undefined;
  const compacting = running && status === 'Compacting context' && latest?.kind === 'context'
    && latest.steps.some(step => step.kind === 'context' && !step.result);
  const activePhase = thinking || compacting || activeAction ? latest : undefined;
  const ru = useContext(TraceRussian);
  const separateStatus = running
    ? !activePhase && (notice || (status === 'Responding' ? undefined : 'Preparing response…'))
    : trace.outcome !== 'complete' && trace.outcome !== 'running' && latest?.kind !== 'response' ? outcomes[trace.outcome] : undefined;

  return <Trace className="activity-timeline" aria-label="Response activity">
    {phases.map(phase => {
      const { kind, steps } = phase;
      const live = activePhase === phase;
      const action = live && kind === 'actions' ? activeAction : undefined;
      const working = live && !notice;
      const summary = kind === 'actions' ? actionSummary(steps) : undefined;
      const Icon = kind === 'reasoning' ? Sparkles : kind === 'context' ? Layers
        : actionIcons[action?.icon ?? summary?.icon ?? 'tool'];
      const duration = Math.max(0, (working ? elapsed : phase.end ?? trace.duration) - phase.at);
      const context = steps.find(step => step.kind === 'context');
      const rawLabel = kind === 'reasoning' ? working ? thinkingLabel(duration) : `Thought for ${formatDuration(duration)}`
        : kind === 'context' ? working ? 'Compacting context…' : context?.result ? 'summary' in context.result
          ? 'Context automatically compacted' : 'Context compaction skipped' : 'Context compaction interrupted'
        : kind === 'actions' ? live && notice ? notice : action?.live ?? summary?.label
        : trace.outcome === 'complete' || trace.outcome === 'running' ? 'Response activity' : outcomes[trace.outcome];
      const label = chatStatus(rawLabel ?? '', ru);
      const usingBrowser = working && action?.icon === 'browser';
      const browserDuration = steps.reduce((total, step) => step.kind === 'tool' && step.browserAt !== undefined && step.finishedAt !== undefined
        ? total + Math.max(0, step.finishedAt - step.browserAt) : total, 0);
      return <TraceCollapsible className="thought-trace" key={phase.id} defaultOpen={code && kind === "actions" && steps.some(step => step.kind === "tool" && !!step.fileAction)} data-phase={kind} data-action={action?.icon}>
        <TraceCollapsibleTrigger className="thought-line" data-working={working || undefined}>
          {kind === 'context' ? <Marker render={<span/>} variant="separator"><MarkerContent>{label}</MarkerContent></Marker> : kind === 'reasoning' ? <ReasoningStatus label={working ? label : 'Thinking…'} doneLabel={ru ? 'Обдумывание' : 'Thought for'} working={working} glyph={<Brain size={16}/>} color="var(--text-secondary)" glyphColor="var(--text-secondary)" elapsed={duration / 1000} collapsible={false}/> : <>
          {usingBrowser ? <span className="thought-browser-icon" aria-hidden="true"><Globe size={16} /></span> : <Icon size={16} aria-hidden="true" />}
          <span className="thought-label" role={live ? 'status' : undefined}>
            {label}
          </span></>}
          {!live && browserDuration > 0 && <span className="thought-browser-result"><Globe size={13} aria-hidden="true" />
            Browser · {formatDuration(browserDuration)}</span>}
          {((working && kind !== 'reasoning' && duration >= 1000) || kind === 'response') && <span className="thought-timer" aria-hidden="true">{formatDuration(duration)}</span>}
        </TraceCollapsibleTrigger>
        <TraceCollapsibleContent>
        {steps.length > 0 ? <ol className="trace-steps" aria-label={kind === 'reasoning' ? 'Model reasoning' : 'Action details'}>
          {steps.map(step => <li key={step.id}><Step step={step} running={live} onReview={onReview} onPreview={onPreview} onScenarioSaved={onScenarioSaved} /></li>)}
        </ol> : <p className="trace-placeholder">No activity was reported.</p>}
        </TraceCollapsibleContent>
      </TraceCollapsible>;
    })}
    {separateStatus && <div className="thought-line" data-working={running && !notice || undefined}>
      <Activity size={16} aria-hidden="true" /><span className="thought-label" role={running ? 'status' : undefined}>{chatStatus(separateStatus, ru)}</span>
    </div>}
  </Trace>;
}
