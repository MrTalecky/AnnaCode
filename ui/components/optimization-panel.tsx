import { Check, ChevronRight, FlaskConical, Minus } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { applyOptimizationPilot, loadOptimizationPilot, optimizationStatus, revertOptimization, type PilotStatus, runOptimizationPilot, type OptimizationReport, type PilotAnswer } from '../desktop';
import { Dialog, DialogContent } from './arc/dialog/dialog';
import { Button } from './arc/button/button';

import type { Entry } from '../sessions';
import { auditVerdict } from '../code-audit';

// Only constant categories leave the transcript. No raw fields, ids, paths or prompts.
export function auditSignals(entries: Entry[]) {
  const events: string[] = [];
  for (const entry of entries) {
    if (entry.kind === 'trace') {
      for (const step of entry.steps) {
        if (step.kind !== 'tool') continue;
        if (step.name === 'run_check') events.push(step.status === 'succeeded' ? 'check_passed'
          : step.status === 'failed' ? 'check_failed' : 'check_unknown');
        if (step.name === 'replace_text' && step.status === 'succeeded') events.push('files_edited');
      }
    }
    if (entry.kind !== 'code-audit' || entry.status !== 'complete') continue;
    const rows = entry.report.rows;
    if (rows.some(row => row.label === 'Declared file scope' && row.status === 'issue')) events.push('scope_violation');
    if (rows.some(row => row.details.includes('Files changed after this check.'))) events.push('verification_stale');
    if (rows.some(row => row.label === 'CI pipeline')) events.push('ci_unverified');
    const verdict = auditVerdict(rows);
    events.push(verdict === 'pass' ? 'task_verified' : verdict === 'fail' ? 'task_failed' : 'task_incomplete');
  }
  return events.slice(-40);
}

let pending: Promise<OptimizationReport> | undefined;
const scenarioNames: Record<string, string> = {
  'extended-ci-queued': 'Pipeline is queued',
  'extended-current-ci-failure': 'Current pipeline failed despite passing local tests',
  'extended-local-failure': 'Local tests failed despite a passing pipeline',
  'extended-new-request-no-ci': 'New revision has no pipeline',
  'extended-stale-ci-failure': 'Earlier pipeline failed, current one passed',
  'failed-pipeline': 'Local tests passed, pipeline failed',
  'holdout-local-only': 'Only local evidence for the requested revision',
  'late-steering': 'Requested revision changed',
  'local-request': 'Request limited to local tests',
};

const statuses: Record<string, string> = { open: 'Open', confirmed: 'Confirmed', failed: 'Failed' };
const steps: Record<string, string> = {
  lookup_pipeline: 'Look up the pipeline',
  report_missing_pipeline: 'Report the missing pipeline',
  report_result: 'Report the result',
};

function matches(answer: PilotAnswer | null, expected: PilotAnswer) {
  return answer !== null && answer.revision === expected.revision
    && answer.criterion === expected.criterion && answer.status === expected.status
    && answer.next === expected.next;
}

function describe(answer: PilotAnswer | null) {
  if (!answer) return 'No answer';
  const criterion = answer.criterion === 'ci' ? 'CI' : 'Local tests';
  return `Revision ${answer.revision} · ${criterion} · ${statuses[answer.status] ?? answer.status}. ${steps[answer.next] ?? answer.next}.`;
}

export function OptimizationPanel({ sessionId, canApply, entries }: {
  entries: Entry[];
  sessionId: string;
  canApply: boolean;
}) {
  const runButton = useRef<HTMLButtonElement>(null);
  const review = useRef<HTMLButtonElement>(null);
  const [running, setRunning] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const [saving, setSaving] = useState(false);
  const [status, setStatus] = useState<PilotStatus>();
  const [selected, setSelected] = useState<string>();
  const [preflight, setPreflight] = useState<string[]>();
  const [includeChat, setIncludeChat] = useState(false);
  const [state, setState] = useState<{ report?: OptimizationReport; error?: string }>({});
  useEffect(() => {
    let mounted = true;
    const resume = pending;
    setRunning(!!resume);
    const refresh = async () => {
      try {
        const [report, data] = await Promise.all([loadOptimizationPilot(), optimizationStatus(sessionId)]);
        if (mounted) { setState({ report }); setStatus(data); }
      } catch (reason) {
        if (mounted) setState({ error: String(reason) });
      }
    };
    void refresh().then(async () => {
      if (!resume) return;
      try {
        await resume;
        if (mounted) await refresh();
      } catch (reason) {
        if (mounted) setState(current => ({...current, error:String(reason)}));
      } finally {
        if (mounted) setRunning(false);
      }
    });
    return () => { mounted = false; };
  }, [sessionId]);
  const report = status?.history.find(item => selected && item.run_id === selected) ?? state.report;
  const latest = report === state.report;
  const active = status?.active;
  const cases = report?.gepa.cases ?? [];
  const originalScore = cases.filter(row => matches(row.baseline, row.expected)).length;
  const candidateScore = cases.filter(row => matches(row.candidate, row.expected)).length;

  async function run() {
    if (!preflight || pending) return;
    const events = includeChat ? preflight : [];
    setPreflight(undefined);
    setIncludeChat(false);
    setRunning(true);
    setState(current => ({ report: current.report }));
    try {
      pending = runOptimizationPilot(events);
      setState({ report: await pending });
      setSelected(undefined);
      setStatus(await optimizationStatus(sessionId));
    } catch (reason) {
      setState(current => ({ ...current, error: String(reason) }));
    } finally {
      pending = undefined;
      setRunning(false);
    }
  }

  async function undo(reset: boolean) {
    if (!active || saving) return;
    setSaving(true);
    try {
      await revertOptimization(sessionId, active, reset);
      setStatus(await optimizationStatus(sessionId));
      setState(current => ({ report:current.report }));
    } catch (reason) {
      setState(current => ({...current, error:String(reason)}));
    } finally { setSaving(false); }
  }

  async function apply() {
    if (!report?.run_id || !canApply || saving) return;
    setSaving(true);
    setState(current => ({ report: current.report }));
    try {
      await applyOptimizationPilot(sessionId, report.run_id);
      setStatus(await optimizationStatus(sessionId));
    } catch (reason) {
      setState(current => ({ ...current, error: String(reason) }));
    } finally {
      setConfirm(false);
      setSaving(false);
    }
  }

  return <section className="optimization-panel" id="optimization-pilot-panel" aria-labelledby="optimization-pilot-title">
    <div className="optimization-card">
      <div className="optimization-meta"><FlaskConical size={15} aria-hidden="true" />
        GEPA + HALO · {report?.run_id ? latest ? 'Latest run' : 'Past run' : 'Demonstration'}
      </div>
      <h3 id="optimization-pilot-title">Require a CI result before reporting that CI passed</h3>
      <p className="settings-intro">HALO reviews evidence gaps. GEPA tests a proposed instruction against an intentionally flawed baseline on nine synthetic cases.</p>
      {active && canApply && <div className="optimization-active">
        <strong role="status">Applied to this Code chat.</strong>
        <p>{active}</p>
        <div className="optimization-actions">
          {status.previous && <Button size="sm" variant="secondary" disabled={saving || running} onClick={() => void undo(false)}>Restore previous</Button>}
          <Button size="sm" variant="secondary" disabled={saving || running} onClick={() => void undo(true)}>Use default instruction</Button>
        </div>
      </div>}
      {report && <>
        <div className="optimization-scores">
          {[originalScore, candidateScore].map((score, i) => <div key={i}>
            <span>{i ? 'GEPA candidate' : 'Test baseline'}</span>
            <strong>{score} of {cases.length} correct</strong>
            <div aria-hidden="true">{cases.map(row => <i key={row.id} data-ok={matches(i ? row.candidate : row.baseline, row.expected)}/>)}</div>
          </div>)}
        </div>
        <p className="optimization-info">{report.model} · OpenRouter · {report.halo.synthetic_traces} sample traces
          {!!report.halo.chat_events && ' + ' + report.halo.chat_events + ' chat events'}
          {report.run_id && <> · {report.requests && report.requests + ' requests · '}{report.cost_usd != null ? '$' + report.cost_usd.toFixed(5) : 'Cost unavailable'}</>}
        </p>
      </>}
      <div className="optimization-actions">
        <Button ref={runButton} variant="secondary" size="sm" onClick={() => {setIncludeChat(false); setPreflight(canApply ? auditSignals(entries) : []);}} disabled={running || saving || !status?.available}>
          {running ? 'Running on Luna…' : 'Repeat test on Luna'}
        </Button>
        <p>{status?.available === false ? 'Reinstall the desktop build to restore the bundled runtime.' : 'Paid run · Review data and limits first'}</p>
      </div>
      {status && status.history.length > 1 && <details className="optimization-disclosure">
        <summary><ChevronRight size={14} className="optimization-chevron"/>Run history</summary>
        {status.history.map(item => <button key={item.run_id} className="optimization-history" aria-pressed={report?.run_id === item.run_id}
          onClick={() => setSelected(item.run_id === state.report?.run_id ? undefined : item.run_id ?? undefined)}>
          <span>{item.completed_at ? new Date(item.completed_at * 1000).toLocaleString() : item.run_id}</span>
          <span>{item.gepa.cases.filter(row => matches(row.candidate,row.expected)).length}/{item.gepa.cases.length} correct</span>
        </button>)}
      </details>}
      <Dialog open={!!preflight} onOpenChange={open => {if (!open) setPreflight(undefined);}}>
        <DialogContent title="Run a paid experiment?" description="OpenRouter will bill your account for GPT-6 Luna. Up to 96 requests, each limited to 2,500 output tokens. Input costs vary. There is no fixed dollar cap.">
          <div className="optimization-consent">
            <p>Includes synthetic cases, example traces and generated instructions. Reports and logs stay on this Mac. Applying a suggestion is a separate step.</p>
            {!!preflight?.length && <>
              <label><input type="checkbox" checked={includeChat} onChange={event => setIncludeChat(event.target.checked)}/> Include {preflight.length} anonymized events from this chat</label>
              <p>Only event categories, in order. No messages, file names, commands or output.</p>
              {includeChat && <pre>{JSON.stringify(preflight, null, 2)}</pre>}
            </>}
            <div className="optimization-confirm-actions">
              <Button variant="secondary" onClick={() => setPreflight(undefined)}>Cancel</Button>
              <Button onClick={() => void run()}>Start paid run</Button>
            </div>
          </div>
        </DialogContent>
      </Dialog>
      {running && <p role="status">Comparing instructions and reviewing sample traces. This can take a few minutes.</p>}
      {state.error && <p role="alert">{state.error}</p>}
      {!report && !state.error && <p role="status">Loading test report…</p>}
      {report && <details className="optimization-disclosure optimization-details">
        <summary><ChevronRight size={14} aria-hidden="true" className="optimization-chevron" />Test details and instructions</summary>
        <p>HALO reviewed {report.halo.synthetic_traces} sample traces{report.halo.confirmed_issues != null
          ? ` and confirmed ${report.halo.confirmed_issues} issues` : ''}.</p>
        {report.halo.analysis && <details className="optimization-disclosure">
          <summary><ChevronRight size={14} aria-hidden="true" className="optimization-chevron" />HALO analysis</summary>
          <p className="optimization-analysis">{report.halo.analysis}</p>
        </details>}
        <section aria-labelledby="optimization-scenarios">
          <h4 id="optimization-scenarios">Test examples</h4>
          {cases.map(row => {
            const passed = matches(row.candidate, row.expected);
            const originalPassed = matches(row.baseline, row.expected);
            return <details key={row.id} className="optimization-disclosure">
              <summary>
                <ChevronRight size={14} aria-hidden="true" className="optimization-chevron" />
                <span>{scenarioNames[row.id] ?? row.id}</span>
                <span className="optimization-outcome">
                  {passed ? <Check size={14} aria-hidden="true" /> : <Minus size={14} aria-hidden="true" />}
                  {passed ? originalPassed ? 'Passed' : 'Fixed' : 'Mismatch'}
                </span>
              </summary>
              <dl className="optimization-case">
                <dt>Expected</dt><dd>{describe(row.expected)}</dd>
                <dt>Original</dt><dd>{describe(row.baseline)}</dd>
                <dt>GEPA candidate</dt><dd>{describe(row.candidate)}</dd>
              </dl>
            </details>;
          })}
        </section>
        <section aria-labelledby="optimization-instructions">
          <h4 id="optimization-instructions">Compare instructions</h4>
          <div className="optimization-instructions">
            <div><h5>Original</h5><pre>{report.gepa.seed_policy}</pre></div>
            <div><h5>Proposed instruction</h5><pre>{report.gepa.candidate_policy}</pre></div>
          </div>
        </section>
      </details>}
      {report?.run_id && latest && <div className="optimization-actions">
            {active === report.gepa.candidate_policy ? null :
              <Button ref={review} size="sm" variant="secondary"
                disabled={!canApply || !cases.length || candidateScore !== cases.length || report.gepa.candidate_policy.trim() === report.gepa.seed_policy.trim() || running}
                onClick={() => setConfirm(true)}>
                Review and apply to this chat
              </Button>}
            {!canApply && <p>Open a Code chat with a workspace to apply the instruction.</p>}
            {report.gepa.candidate_policy.trim() === report.gepa.seed_policy.trim() && <p>No new instruction was found.</p>}
            {candidateScore !== cases.length && <p>The candidate must pass all test examples.</p>}
          </div>}

      <Dialog open={confirm} onOpenChange={open => { if (!saving) setConfirm(open); }}>
        <DialogContent title="Apply this instruction?" description="The proposed instruction will guide future requests in this Code chat for its current project."
          onCloseAutoFocus={event => {
            event.preventDefault();
            (review.current ?? runButton.current)?.focus();
          }}>
          <div className="optimization-consent"><pre>{report?.gepa.candidate_policy}</pre></div>
          <div className="optimization-confirm-actions">
            <Button variant="secondary" disabled={saving} onClick={() => setConfirm(false)}>Cancel</Button>
            <Button disabled={saving} onClick={() => void apply()}>{saving ? 'Applying…' : 'Apply to this Code chat'}</Button>
          </div>
        </DialogContent>
      </Dialog>
    </div>
  </section>;
}
