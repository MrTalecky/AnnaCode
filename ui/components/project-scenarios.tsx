import { Camera, History, Play } from 'lucide-react';
import { useEffect, useState } from 'react';
import { listProjectScenarios, projectScenarioHistory, runProjectScenario, type Artifact, type SavedScenario, type SavedScenarioRun } from '../desktop';
import { Button } from './arc/button/button';

export function ProjectScenarios({ project, revision, onScreenshot }: {
  project: string; revision: number; onScreenshot: (file: Artifact) => void;
}) {
  const [scenarios, setScenarios] = useState<SavedScenario[]>();
  const [running, setRunning] = useState<string>();
  const [listError, setListError] = useState('');
  const [reload, setReload] = useState(0);

  useEffect(() => {
    let current = true;
    listProjectScenarios(project).then(rows => {
      if (!current) return;
      setScenarios(rows);
      setListError('');
    }).catch(issue => { if (current) setListError(String(issue)); });
    return () => { current = false; };
  }, [project, revision, reload]);

  async function run(id: string) {
    setRunning(id);
    try { return await runProjectScenario(project, id); }
    finally { setRunning(undefined); }
  }

  return <section className="project-scenarios" aria-label="Saved scenarios">
    <h2>Saved scenarios</h2>
    {listError && <p className="activity-error" role="status">{listError}
      <Button size="sm" variant="ghost" onClick={() => setReload(value => value + 1)}>Retry</Button>
    </p>}
    {!scenarios && !listError && <p className="subtle" role="status">Loading scenarios…</p>}
    {scenarios?.length === 0 && <p className="subtle">Use Save scenario in a Code trace to add a scenario to this project.</p>}
    {scenarios?.map(scenario => <ScenarioRow key={scenario.id} scenario={scenario} project={project} revision={revision}
      running={running} onRun={run} onScreenshot={onScreenshot} />)}
  </section>;
}

function ScenarioRow({ scenario, project, revision, running, onRun, onScreenshot }: {
  scenario: SavedScenario; project: string; revision: number; running?: string;
  onRun: (id: string) => Promise<SavedScenarioRun>; onScreenshot: (file: Artifact) => void;
}) {
  const [open, setOpen] = useState(false);
  const [runs, setRuns] = useState<SavedScenarioRun[]>();
  const [next, setNext] = useState<string>();
  const [loadingMore, setLoadingMore] = useState(false);
  const [error, setError] = useState('');
  const [reload, refresh] = useState(0);

  useEffect(() => {
    if (!open) return;
    let current = true;
    projectScenarioHistory(project, scenario.id).then(page => {
      if (!current) return;
      setRuns(page.runs);
      setNext(page.next ?? undefined);
    }).catch(issue => { if (current) setError(String(issue)); });
    return () => { current = false; };
  }, [open, project, revision, reload, scenario.id]);

  async function run() {
    setOpen(true);
    setError('');
    try {
      const result = await onRun(scenario.id);
      setRuns(current => [result, ...(current ?? []).filter(run => run.id !== result.id)]);
    } catch (issue) { setError(String(issue)); }
    finally { refresh(value => value + 1); }
  }

  async function more() {
    if (!next || loadingMore) return;
    setLoadingMore(true);
    setError('');
    try {
      const page = await projectScenarioHistory(project, scenario.id, next);
      setRuns(current => [...(current ?? []), ...page.runs.filter(run => !current?.some(item => item.id === run.id))]);
      setNext(page.next ?? undefined);
    } catch (issue) { setError(String(issue)); }
    finally { setLoadingMore(false); }
  }

  return <article className="saved-scenario">
    <header>
      <div>
        <h3>{scenario.title}</h3>
        <span className="changes-meta">{scenario.viewport === 'mobile' ? 'Mobile' : 'Desktop'} · {scenario.steps} {scenario.steps === 1 ? 'step' : 'steps'}{scenario.path ? ` · ${scenario.path}` : ''}</span>
      </div>
      <Button size="sm" variant="ghost" aria-expanded={open} aria-label={`History for ${scenario.title}`}
        onClick={() => { setOpen(!open); setError(''); }}><History size={15} />History</Button>
      <Button size="sm" variant="secondary" disabled={!!running || !scenario.runnable} aria-label={`Run ${scenario.title}`}
        title={scenario.runnable ? undefined : 'Start a preview for this project first'}
        onClick={() => void run()}><Play size={14} />{running === scenario.id ? 'Running…' : 'Run'}</Button>
    </header>
    {!scenario.runnable && <p className="changes-meta">Start this project's preview once to enable Run.</p>}
    {error && <p className="activity-error" role="status">{error}</p>}
    {open && <div className="saved-scenario-history">
      {running === scenario.id && <p className="changes-meta" role="status">Running in Chromium…</p>}
      {!runs && !error && <p className="changes-meta">Loading runs…</p>}
      {runs?.length === 0 && <p className="changes-meta">No runs yet.</p>}
      {runs?.map(run => <RunDetails key={run.id} run={run}
        onScreenshot={path => onScreenshot({ project, path })} />)}
      {next && <Button size="sm" variant="ghost" disabled={loadingMore} onClick={() => void more()}>
        {loadingMore ? 'Loading…' : 'Show older runs'}
      </Button>}
    </div>}
  </article>;
}

function RunDetails({ run, onScreenshot }: { run: SavedScenarioRun; onScreenshot: (path: string) => void }) {
  const last = run.attempts.at(-1);
  const status = last ? last.passed ? 'Passed' : last.error ? 'Error' : 'Failed' : 'Interrupted';
  const date = new Date(run.started_at);
  const validDate = !Number.isNaN(date.getTime());
  return <details className="saved-scenario-run">
    <summary>
      <time dateTime={validDate ? date.toISOString() : undefined}>{validDate ? date.toLocaleString([], { dateStyle: 'medium', timeStyle: 'short' }) : 'Unknown date'}</time>
      <span className="changes-meta">{run.source === 'agent' ? 'Code' : 'Manual'} · {run.attempts.length} {run.attempts.length === 1 ? 'attempt' : 'attempts'}</span>
      <span className="trace-state" data-state={status}>{status}</span>
    </summary>
    {run.attempts.map(attempt => <section key={attempt.number} aria-label={`Attempt ${attempt.number}`}>
      <h4>Attempt {attempt.number}<span className="trace-state" data-state={attempt.passed ? 'Passed' : 'Failed'}>{attempt.passed ? 'Passed' : 'Failed'}</span></h4>
      {attempt.error && <p className="scenario-error">{attempt.error}</p>}
      <ol className="scenario-steps" aria-label="Scenario steps">
        {attempt.labels.map((label, index) => {
          const result = attempt.steps[index];
          const verdict = result ? result.passed ? 'Passed' : 'Failed' : 'Skipped';
          const path = result?.screenshot;
          return <li key={index}>
            <div className="scenario-step-title"><span>{label}</span><span className="trace-state" data-state={verdict}>{verdict}</span></div>
            {result?.detail && <p className="scenario-step-detail">{result.detail}</p>}
            {result?.screenshot_error && <p className="scenario-error">{result.screenshot_error}</p>}
            {path && /^preview-scenario-[a-z0-9-]+\.png$/u.test(path) && <button type="button" className="trace-review-link"
              aria-label={`View screenshot for ${label}`} onClick={() => onScreenshot(path)}>
              <Camera size={14} aria-hidden="true" /> View screenshot
            </button>}
          </li>;
        })}
      </ol>
    </section>)}
  </details>;
}
