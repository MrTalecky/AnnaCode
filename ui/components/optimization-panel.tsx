import { ArrowRight, Check, ChevronRight, Minus, X } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { applyOptimizationPilot, loadOptimizationPilot, runOptimizationPilot, type OptimizationReport, type PilotAnswer } from '../desktop';
import { Dialog, DialogContent } from './arc/dialog/dialog';
import { Button } from './shadcn/button';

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

export function OptimizationPanel({ onClose, sessionId, canApply }: {
  onClose: () => void;
  sessionId: string;
  canApply: boolean;
}) {
  const close = useRef<HTMLButtonElement>(null);
  const review = useRef<HTMLButtonElement>(null);
  const [running, setRunning] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const [saving, setSaving] = useState(false);
  const [applied, setApplied] = useState<string>();
  const [state, setState] = useState<{ report?: OptimizationReport; error?: string }>({});
  useEffect(() => {
    close.current?.focus();
    let mounted = true;
    void loadOptimizationPilot().then(report => {
      if (mounted) setState({ report });
    }, () => {
      if (mounted) setState({ error: 'Could not load the pilot report. Close and reopen the panel to try again.' });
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
    <header className="changes-heading">
      <h2 id="optimization-pilot-title">GEPA / HALO</h2>
      <Button ref={close} variant="ghost" size="icon" aria-label="Close GEPA / HALO report" onClick={onClose}>
        <X size={16} aria-hidden="true" />
      </Button>
    </header>
    <div className="optimization-content">
      <div className="optimization-actions">
        <Button size="sm" onClick={() => void run()} disabled={running || (!report && !state.error)}>
          {running ? 'Running on Luna…' : 'Run on Luna'}
        </Button>
        <p>Synthetic CI scenarios and traces are sent to Luna via OpenRouter.</p>
      </div>
      {running && <p role="status">Comparing instructions and analyzing synthetic traces. This can take a few minutes.</p>}
      {state.error && <p role="alert">{state.error}</p>}
      {!report && !state.error && <p role="status">Loading pilot report…</p>}
      {report && <>
        <div className="optimization-overview">
          <h3>Holdout results</h3>
          <div className="optimization-scores">
            <div><span>Original</span><strong>{originalScore}/{cases.length}</strong></div>
            <ArrowRight size={18} aria-hidden="true" />
            <div><span>GEPA candidate</span><strong>{candidateScore}/{cases.length}</strong></div>
          </div>
          <p>{report.run_id ? 'Latest run' : 'Saved synthetic pilot'} · {report.model}</p>
          <p>HALO reviewed {report.halo.synthetic_traces} traces{report.halo.confirmed_issues != null
            ? ` with ${report.halo.confirmed_issues} confirmed issues` : ''}.{report.halo.cost_usd
            ? ` Cost: $${report.halo.cost_usd}.` : ''}</p>
          {report.halo.analysis && <details className="optimization-disclosure">
            <summary><ChevronRight size={14} aria-hidden="true" className="optimization-chevron" />HALO analysis</summary>
            <p className="optimization-analysis">{report.halo.analysis}</p>
          </details>}
        </div>
        <section aria-labelledby="optimization-scenarios">
          <h3 id="optimization-scenarios">Scenarios</h3>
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
          <h3 id="optimization-instructions">Compare instructions</h3>
          <div className="optimization-instructions">
            <div><h4>Original</h4><pre>{report.gepa.seed_policy}</pre></div>
            <div><h4>GEPA candidate</h4><pre>{report.gepa.candidate_policy}</pre></div>
          </div>
          {report.run_id && <div className="optimization-actions">
            {applied === report.run_id ? <p role="status">Applied to this Code chat.</p> :
              <Button ref={review} size="sm" variant="secondary"
                disabled={!canApply || !cases.length || candidateScore !== cases.length || running}
                onClick={() => setConfirm(true)}>
                Review and apply
              </Button>}
            {!canApply && <p>Open a Code chat with a workspace to apply the instruction.</p>}
            {candidateScore !== cases.length && <p>The candidate must pass every holdout scenario.</p>}
          </div>}
        </section>
      </>}
      <Dialog open={confirm} onOpenChange={open => { if (!saving) setConfirm(open); }}>
        <DialogContent title="Apply this instruction?" description="The candidate will guide future turns in this Code chat. It will not change other chats or the original instruction."
          onCloseAutoFocus={event => {
            event.preventDefault();
            (review.current ?? close.current)?.focus();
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
