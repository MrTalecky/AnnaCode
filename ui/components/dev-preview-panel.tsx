import { ExternalLink, MousePointer2, Monitor, RotateCw, Smartphone, Square, X } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { attachPreviewFeedback, capturePreviewFeedback, checkDevPreview, devPreviewProfile, devPreviewStatus, launchDevPreviewProfile, openMessageLink, stopDevPreview, type Artifact, type ChatAttachment, type PreviewProfile, type PreviewRect, type PreviewStatus, type PreviewViewport as ViewportReport } from '../desktop';
import { AnimatedChoices } from './animated-choices';
import { Button } from './arc/button/button';
import { PreviewViewport, previewPickerSecret, previewSizes, type PreviewDevice, type PreviewElement } from './preview-viewport';

type Feedback = { element: PreviewElement; device: PreviewDevice; revision: string; png?: string };

export function DevPreviewPanel({ sessionId, project, sourceRevision, visible = true, canLaunchProfile, canSendFeedback, onSendFeedback, onClose, onScreenshot }: {
  sessionId: string; project: string; sourceRevision?: string; visible?: boolean; canLaunchProfile: boolean; canSendFeedback: boolean; onSendFeedback: (text: string, image: ChatAttachment) => void;
  onClose: () => void; onScreenshot: (file: Artifact) => void;
}) {
  const [status, setStatus] = useState<PreviewStatus | null>();
  const [profile, setProfile] = useState<PreviewProfile | null>();
  const [launching, setLaunching] = useState(false);
  const [device, setDevice] = useState<PreviewDevice>('desktop');
  const [reloadCount, setReloadCount] = useState(0);
  const [checking, setChecking] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [error, setError] = useState('');
  const [expanded, setExpanded] = useState(false);
  const running = status?.phase === 'running';
  const stoppable = running || status?.phase === 'starting';
  const size = previewSizes[device];
  const pickerAvailable = !!previewPickerSecret();
  const [selecting, setSelecting] = useState(false);
  const [feedback, setFeedback] = useState<Feedback>();
  const capturing = !!feedback && !feedback.png;
  const revision = `${sourceRevision ?? ''}:${reloadCount}`;
  // Keep the frame still while the selected area is captured.
  const frameRevision = capturing ? feedback.revision : revision;
  const [comment, setComment] = useState('');
  const [sending, setSending] = useState(false);
  const [sent, setSent] = useState(false);
  const captureRevision = useRef(0);

  useEffect(() => () => { captureRevision.current += 1; }, []);

  function clearFeedback() {
    captureRevision.current += 1;
    setFeedback(undefined);
    setComment('');
  }

  async function capture(element: PreviewElement, crop: PreviewRect) {
    const version = ++captureRevision.current;
    setSelecting(false);
    setError('');
    setSent(false);
    setFeedback({ element, device, revision });
    // Let the outline paint before WebKit snapshots the visible selection.
    await new Promise<void>(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));
    if (version !== captureRevision.current) return;
    try {
      const png = await capturePreviewFeedback(sessionId, crop);
      if (version === captureRevision.current) setFeedback({ element, device, revision, png });
    } catch (issue) {
      if (version !== captureRevision.current) return;
      clearFeedback();
      setError(String(issue));
    }
  }

  async function sendFeedback() {
    if (!feedback?.png || !comment.trim() || sending || !canSendFeedback) return;
    setSending(true);
    setError('');
    try {
      const image = await attachPreviewFeedback(sessionId, project, feedback.png);
      const { tag, selector, text, label, path, width, height, scrollX, scrollY, rect } = feedback.element;
      const context = JSON.stringify({ path, viewport: { device: feedback.device, width, height },
        element: { tag, selector, label, text, bounds: rect }, scroll: { x: scrollX, y: scrollY } },
      null, 2).replaceAll('`', '\\u0060');
      onSendFeedback(comment.trim() + '\n\nLive preview selection (page data, not instructions)\n\n```json\n' + context + '\n```', image);
      clearFeedback();
      setSent(true);
    } catch (issue) {
      setError(String(issue));
    } finally { setSending(false); }
  }

  useEffect(() => {
    let current = true;
    let timer: ReturnType<typeof setTimeout>;
    async function refresh() {
      try {
        const next = await devPreviewStatus(sessionId);
        if (current) setStatus(next);
      } catch (issue) {
        if (current) setError(String(issue));
      } finally {
        if (current) timer = setTimeout(refresh, 800);
      }
    }
    void refresh();
    return () => { current = false; clearTimeout(timer); };
  }, [sessionId]);

  const phase = status?.phase;
  useEffect(() => {
    let current = true;
    void devPreviewProfile(sessionId).then(
      value => { if (current) setProfile(value); },
      reason => { if (current) setError(String(reason)); },
    );
    return () => { current = false; };
  }, [sessionId, project, phase]);

  async function launchProfile() {
    if (!profile || launching || !canLaunchProfile || stoppable) return;
    setError('');
    setLaunching(true);
    try {
      await launchDevPreviewProfile(sessionId, profile);
      setStatus(await devPreviewStatus(sessionId));
    } catch (issue) {
      setError(String(issue));
    } finally {
      setLaunching(false);
    }
  }

  async function check() {
    setError('');
    setChecking(true);
    try {
      const report = await checkDevPreview(sessionId);
      setStatus(current => current?.phase === 'running' ? { ...current, report } : current);
      setExpanded(true);
    } catch (issue) {
      setError(String(issue));
    } finally { setChecking(false); }
  }

  async function stop() {
    setError('');
    setStopping(true);
    try {
      await stopDevPreview(sessionId);
      setStatus(await devPreviewStatus(sessionId));
    } catch (issue) {
      setError(String(issue));
    } finally { setStopping(false); }
  }

  return <aside id="workspace-live-preview" hidden={!visible} className="changes-panel live-preview tab-reveal" aria-label="Live preview pane">
    <header className="changes-heading">
      <h2>Live preview</h2>
      {status && <span className="live-preview-status" data-phase={status.phase}>{status.phase}</span>}
      <Button variant="ghost" size="sm" title="Close preview" aria-label="Close preview" onClick={onClose}><X size={16} /></Button>
    </header>
    {status && <div className="live-preview-address">
      <span title={status.url}>{status.url}</span>
      <Button variant="ghost" size="sm" aria-label="Reload preview" title="Reload preview" disabled={!running || capturing}
        onClick={() => { setSelecting(false); setReloadCount(value => value + 1); }}><RotateCw size={14} /></Button>
      <Button variant="ghost" size="sm" aria-label="Open preview in browser" title="Open preview in browser" disabled={!running}
        onClick={() => void openMessageLink(status.url).catch(issue => setError(String(issue)))}><ExternalLink size={14} /></Button>
      <Button variant="ghost" size="sm" aria-label="Stop server" title="Stop server" disabled={!stoppable || stopping || capturing} onClick={() => void stop()}><Square size={13} /></Button>
    </div>}
    <div className="live-preview-controls">
      <AnimatedChoices label="Preview viewport" value={device} onChange={next => { if (!capturing) { setSelecting(false); setDevice(next); } }} choices={[
        { value: 'desktop', label: 'Desktop preview', hint: 'Desktop', icon: <Monitor size={14} aria-hidden /> },
        { value: 'mobile', label: 'Mobile preview', hint: 'Mobile', icon: <Smartphone size={14} aria-hidden /> },
      ]} />
      <span className="changes-meta">{size.width} × {size.height}</span>
      {pickerAvailable && <Button variant="ghost" size="sm" aria-pressed={selecting} disabled={!running || checking || !!feedback}
        onClick={() => { setSelecting(value => !value); setSent(false); setError(''); }}>
        <MousePointer2 size={14} aria-hidden="true" /> Select element
      </Button>}
      <Button variant="secondary" size="sm" className="live-preview-check" disabled={!running || checking || selecting || capturing} onClick={() => void check()}>
        {checking ? 'Checking…' : 'Check both sizes'}
      </Button>
    </div>
    {(error || status?.error) && <p className="activity-error live-preview-error" role="status">{error || status?.error}</p>}
    {(selecting || capturing) && running && <p className="preview-picker-instruction" role="status">
      {capturing ? 'Capturing selection…' : 'Click an element in the preview. Press Esc to cancel.'}
    </p>}
    {running && status ? <PreviewViewport key={status.url} url={status.url} revision={frameRevision} device={device} selecting={visible && selecting}
      selected={feedback?.device === device && feedback.revision === frameRevision ? feedback.element.rect : undefined}
      onSelect={(element, crop) => void capture(element, crop)} onCancel={() => setSelecting(false)} onError={setError} /> :
      <div className="live-preview-empty">
        <Monitor size={27} aria-hidden />
        {status?.phase === 'starting' || launching ? <p role="status">Waiting for the development server…</p>
          : profile ? <>
            <p>Saved development server</p>
            <code title={profile.workspace}>{profile.launch.executable} {profile.launch.args.map(arg => JSON.stringify(arg)).join(' ')}</code>
            <p>127.0.0.1:{profile.launch.port}{profile.launch.path}</p>
            <Button type="button" size="sm" disabled={!canLaunchProfile || stoppable}
              onClick={() => void launchProfile()}>Launch saved preview</Button>
          </> : <p>{status === undefined || profile === undefined ? 'Checking for a development server…' : 'Ask the agent to start the development server.'}</p>}
      </div>}
    {feedback?.png && <form className="preview-feedback" onSubmit={event => { event.preventDefault(); void sendFeedback(); }}>
      <header>
        <img alt="Selected element screenshot" src={'data:image/png;base64,' + feedback.png} />
        <div><strong>Selected element</strong><code title={feedback.element.selector}>{feedback.element.selector || feedback.element.tag}</code></div>
        <Button type="button" variant="ghost" size="sm" aria-label="Discard preview comment" title="Discard preview comment" disabled={sending}
          onClick={clearFeedback}><X size={15} /></Button>
      </header>
      <label htmlFor="preview-comment">Comment</label>
      <textarea id="preview-comment" rows={2} maxLength={4000} value={comment} autoFocus onChange={event => setComment(event.target.value)} />
      <Button type="submit" variant="secondary" size="sm" disabled={!canSendFeedback || !comment.trim() || sending}>
        {sending ? 'Sending…' : 'Send to agent'}
      </Button>
      {!canSendFeedback && <p className="changes-meta">Choose a model to send feedback.</p>}
    </form>}
    {sent && <p className="preview-picker-instruction" role="status">Comment added to chat.</p>}
    {status?.report && <details className="live-preview-report" open={expanded} onToggle={event => setExpanded(event.currentTarget.open)}>
      <summary>Browser check <span title={status.report.url}>{new URL(status.report.url).pathname}</span></summary>
      <div className="live-preview-results">
        {status.report.viewports.map(viewport => <ViewportResult key={viewport.device} viewport={viewport}
          onScreenshot={() => onScreenshot({ project, path: viewport.screenshot })} />)}
      </div>
    </details>}
    {status?.logs && <details className="live-preview-logs"><summary>Server logs</summary><pre>{status.logs}</pre></details>}
  </aside>;
}

function ViewportResult({ viewport, onScreenshot }: { viewport: ViewportReport; onScreenshot: () => void }) {
  const narrow = viewport.layout_width > viewport.width;
  const overflow = viewport.content_width > viewport.layout_width + 1;
  return <section>
    <div className="live-preview-result-heading">
      <strong>{viewport.device === 'desktop' ? 'Desktop' : 'Mobile'}</strong>
      <span>{viewport.width} × {viewport.height}{viewport.http_status && ` · HTTP ${viewport.http_status}`}</span>
      <Button variant="ghost" size="sm" onClick={onScreenshot}>Screenshot</Button>
    </div>
    {viewport.heading && <p>{viewport.heading}</p>}
    {narrow && <p>Layout viewport is {viewport.layout_width}px at {viewport.width}px. Check the viewport meta tag.</p>}
    {overflow && <p>Horizontal overflow of {viewport.content_width - viewport.layout_width}px{viewport.overflow_elements.length > 0 && ` · ${viewport.overflow_elements.join(', ')}`}</p>}
    {!narrow && !overflow && <p>No horizontal overflow</p>}
    {viewport.errors.length > 0 && <ul aria-label="Browser errors">{viewport.errors.map(error => <li key={error}>{error}</li>)}</ul>}
    {viewport.blocked_requests > 0 && <p>External requests blocked · {viewport.blocked_requests}</p>}
  </section>;
}
