import { Check, ChevronRight, FlaskConical, Minus } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { applyOptimizationPilot, loadOptimizationPilot, runOptimizationPilot, type OptimizationReport, type PilotAnswer } from '../desktop';
import { Dialog, DialogContent } from './arc/dialog/dialog';
import { Button } from './arc/button/button';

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

export function OptimizationPanel({ sessionId, canApply }: {
  sessionId: string;
  canApply: boolean;
}) {
  const runButton = useRef<HTMLButtonElement>(null);
  const review = useRef<HTMLButtonElement>(null);
  const [running, setRunning] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const [saving, setSaving] = useState(false);
  const [applied, setApplied] = useState<string>();
  const [state, setState] = useState<{ report?: OptimizationReport; error?: string }>({});
  useEffect(() => {
    let mounted = true;
    void loadOptimizationPilot().then(report => {
      if (mounted) setState({ report });
    }, () => {
      if (mounted) setState({ error: 'Could not load the test report. Reopen Experiments or repeat the test.' });
    });
    return () => { mounted = false; };
  }, []);
  const report = state.report;
  const cases = report?.gepa.cases ?? [];
  const originalScore = cases.filter(row => matches(row.baseline, row.expected)).length;
  const candidateScore = cases.filter(row => matches(row.candidate, row.expected)).length;

  async function run() {
    setRunning(true);
    setState(current => ({ report: current.report }));
    try {
      setState({ report: await runOptimizationPilot() });
    } catch (reason) {
      setState(current => ({ ...current, error: String(reason) }));
    } finally {
      setRunning(false);
    }
  }

  async function apply() {
    if (!report?.run_id || !canApply || saving) return;
    setSaving(true);
    setState(current => ({ report: current.report }));
    try {
      await applyOptimizationPilot(sessionId, report.run_id);
      setApplied(report.run_id);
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
        {report?.run_id ? 'Latest run · synthetic examples' : 'Demonstration · synthetic examples'}
      </div>
      <h3 id="optimization-pilot-title">Require a CI result before reporting that CI passed</h3>
      <p className="settings-intro">The proposed instruction asks the agent to check CI for the requested revision. A passing local test is evidence for local testing.</p>
      {report && <p className="optimization-result">
        <strong>{candidateScore} of {cases.length} correct</strong> with the proposed instruction. The original got {originalScore} of {cases.length} correct.
      </p>}
      <div className="optimization-actions">
        <Button ref={runButton} variant="secondary" size="sm" onClick={() => void run()} disabled={running}>
          {running ? 'Running on Luna…' : 'Repeat test on Luna'}
        </Button>
        <p>Sends sample cases and traces to Luna via OpenRouter.</p>
      </div>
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
      {report?.run_id && <div className="optimization-actions">
            {applied === report.run_id ? <p role="status">Applied to this Code chat.</p> :
              <Button ref={review} size="sm" variant="secondary"
                disabled={!canApply || !cases.length || candidateScore !== cases.length || running}
                onClick={() => setConfirm(true)}>
                Review and apply to this chat
              </Button>}
            {!canApply && <p>Open a Code chat with a workspace to apply the instruction.</p>}
            {candidateScore !== cases.length && <p>The candidate must pass all test examples.</p>}
          </div>}

      <Dialog open={confirm} onOpenChange={open => { if (!saving) setConfirm(open); }}>
        <DialogContent title="Apply this instruction?" description="The proposed instruction will guide future requests in this Code chat for its current project."
          onCloseAutoFocus={event => {
            event.preventDefault();
            (review.current ?? runButton.current)?.focus();
          }}>
          <div className="optimization-confirm-actions">
            <Button variant="secondary" disabled={saving} onClick={() => setConfirm(false)}>Cancel</Button>
            <Button disabled={saving} onClick={() => void apply()}>{saving ? 'Applying…' : 'Apply to this Code chat'}</Button>
          </div>
        </DialogContent>
      </Dialog>
    </div>
  </section>;
}
