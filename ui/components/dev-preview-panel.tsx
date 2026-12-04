import * as Menu from '@radix-ui/react-dropdown-menu';
import { ArrowLeft, ArrowRight, CornerDownLeft, ExternalLink, MoreHorizontal, MousePointer2, Monitor, RotateCw, Smartphone, Square, Terminal, X } from 'lucide-react';
import { useEffect, useEffectEvent, useRef, useState, type ReactNode } from 'react';
import { attachPreviewFeedback, capturePreviewFeedback, checkDevPreview, devPreviewProfile, devPreviewStatus, launchDevPreviewProfile, openMessageLink, stopDevPreview, type Artifact, type ChatAttachment, type PreviewProfile, type PreviewRect, type PreviewStatus, type PreviewViewport as ViewportReport } from '../desktop';
import { previewRoute, usePreviewNavigation, type PreviewNavigationKind } from '../preview-navigation';
import { AnimatedChoices } from './animated-choices';
import { Button } from './arc/button/button';
import { PreviewViewport, previewPickerSecret, previewSizes, type PreviewDevice, type PreviewElement } from './preview-viewport';

type Feedback = { element: PreviewElement; device: PreviewDevice; revision: number; url: string; png?: string };

export function DevPreviewPanel({ sessionId, project, projectName, panelMenu, sourceRevision, visible = true, canLaunchProfile, canSendFeedback, onSendFeedback, onRunning, onClose, onScreenshot }: {
  sessionId: string; project: string; projectName: string; panelMenu?: ReactNode; sourceRevision?: string; visible?: boolean; canLaunchProfile: boolean; canSendFeedback: boolean; onSendFeedback: (text: string, image: ChatAttachment) => void;
  onRunning?: (running: boolean) => void;
  onClose: () => void; onScreenshot: (file: Artifact) => void;
}) {
  const [status, setStatus] = useState<PreviewStatus | null>();
  const [profile, setProfile] = useState<PreviewProfile | null>();
  const [launching, setLaunching] = useState(false);
  const [device, setDevice] = useState<PreviewDevice>('desktop');
  const [checking, setChecking] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [error, setError] = useState('');
  const [expanded, setExpanded] = useState(false);
  const running = status?.phase === 'running';
  const navigation = usePreviewNavigation(running ? status.url : undefined);
  const [address, setAddress] = useState<string>();
  const stoppable = running || status?.phase === 'starting';
  const pickerAvailable = !!previewPickerSecret();
  const [selecting, setSelecting] = useState(false);
  const [feedback, setFeedback] = useState<Feedback>();
  const capturing = !!feedback && !feedback.png;
  const revision = navigation.revision;
  const previousSource = useRef(sourceRevision);
  const reloadAfterEdit = useEffectEvent(navigation.reload);
  useEffect(() => {
    if (capturing || previousSource.current === sourceRevision) return;
    previousSource.current = sourceRevision;
    reloadAfterEdit();
  }, [sourceRevision, capturing]);
  useEffect(() => { setAddress(undefined); }, [navigation.url]);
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

  function openAddress(input: FormDataEntryValue | null) {
    if (!navigation.url || capturing || typeof input !== 'string') return;
    const url = previewRoute(input, navigation.url);
    if (!url) {
      setError('Enter a route on this preview server, such as /settings.');
      return;
    }
    setSelecting(false);
    setError('');
    setAddress(undefined);
    navigation.open(url);
  }

  function go(offset: -1 | 1) {
    setSelecting(false);
    setError('');
    setAddress(undefined);
    navigation.move(offset);
  }

  function observeRoute(url: string, kind: PreviewNavigationKind, version: number) {
    if (!navigation.url || version !== revision) return;
    const route = previewRoute(url, navigation.url);
    if (!route) return;
    if (route !== navigation.url) {
      if (capturing) clearFeedback();
      setSelecting(false);
    }
    navigation.observed(route, kind, version);
  }

  async function capture(element: PreviewElement, crop: PreviewRect) {
    const url = navigation.url;
    if (!url) return;
    const version = ++captureRevision.current;
    setSelecting(false);
    setError('');
    setSent(false);
    setFeedback({ element, device, revision, url });
    // Let the outline paint before WebKit snapshots the visible selection.
    await new Promise<void>(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));
    if (version !== captureRevision.current) return;
    try {
      const png = await capturePreviewFeedback(sessionId, crop);
      if (version === captureRevision.current) setFeedback({ element, device, revision, url, png });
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
  const hasStatus = status !== undefined;
  const reportRunning = useEffectEvent((active: boolean) => onRunning?.(active));
  useEffect(() => {
    if (hasStatus) reportRunning(phase === 'running');
  }, [phase, hasStatus]);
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
    if (!navigation.url) return;
    const { pathname, search, hash } = new URL(navigation.url);
    setError('');
    setChecking(true);
    try {
      const report = await checkDevPreview(sessionId, pathname + search + hash);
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
      <h2>Preview</h2>
      <Button variant="ghost" size="sm" title="Close preview" aria-label="Close preview" onClick={onClose}><X size={16} aria-hidden="true" /></Button>
      {panelMenu}
    </header>
    <div className="live-preview-session">
      <div className="live-preview-project" title={project}>
        <span className="live-preview-dot" data-phase={status?.phase} aria-hidden="true" />
        <strong>{projectName}</strong>
        <span className="live-preview-status">{status?.phase ?? 'Local'}</span>
      </div>
      {(running || stoppable) && <Menu.Root>
        <Menu.Trigger asChild><Button variant="ghost" size="sm" className="preview-icon" aria-label="Preview actions" title="Preview actions">
          <MoreHorizontal size={16} aria-hidden="true" />
        </Button></Menu.Trigger>
        <Menu.Portal><Menu.Content className="chat-context" align="end" sideOffset={4}>
          <Menu.Item className="chat-context-item" disabled={!running || checking || selecting || capturing}
            onSelect={() => void check()}><Monitor size={14} aria-hidden="true" />{checking ? 'Checking…' : 'Check both sizes'}</Menu.Item>
          <Menu.Item className="chat-context-item" disabled={!running}
            onSelect={() => navigation.url && void openMessageLink(navigation.url).catch(issue => setError(String(issue)))}>
            <ExternalLink size={14} aria-hidden="true" />Open preview in browser
          </Menu.Item>
          <Menu.Item className="chat-context-item" disabled={!stoppable || stopping || capturing}
            onSelect={() => void stop()}><Square size={13} aria-hidden="true" />Stop server</Menu.Item>
        </Menu.Content></Menu.Portal>
      </Menu.Root>}
    </div>
    {status && <div className="live-preview-address">
      <div className="live-preview-history" role="group" aria-label="Preview navigation">
        <Button type="button" variant="ghost" size="sm" className="preview-icon" aria-label="Preview back" title="Back"
          disabled={!navigation.canBack || capturing} onClick={() => go(-1)}><ArrowLeft size={15} aria-hidden="true" /></Button>
        <Button type="button" variant="ghost" size="sm" className="preview-icon" aria-label="Preview forward" title="Forward"
          disabled={!navigation.canForward || capturing} onClick={() => go(1)}><ArrowRight size={15} aria-hidden="true" /></Button>
        <Button type="button" variant="ghost" size="sm" className="preview-icon" aria-label="Reload preview" title="Reload preview"
          disabled={!running || capturing} onClick={() => {
            setSelecting(false);
            setAddress(undefined);
            navigation.reload();
          }}><RotateCw size={15} aria-hidden="true" /></Button>
      </div>
      <form className="live-preview-location" onSubmit={event => {
        event.preventDefault();
        openAddress(new FormData(event.currentTarget).get('address'));
      }}>
        <input name="address" className="live-preview-url" type="text" inputMode="url" aria-label="Preview address" autoComplete="off"
          spellCheck={false} autoCorrect="off" disabled={!running || capturing} title={navigation.url ?? status.url}
          value={address ?? navigation.url ?? status.url} onChange={event => setAddress(event.currentTarget.value)}
          onKeyDown={event => {
            if (event.key !== 'Escape') return;
            event.preventDefault();
            setAddress(undefined);
          }} />
        <Button type="submit" variant="ghost" size="sm" className="preview-icon" aria-label="Open preview address" title="Open address (Enter)"
          disabled={!running || capturing}><CornerDownLeft size={15} aria-hidden="true" /></Button>
      </form>
      <AnimatedChoices label="Preview viewport" className="preview-devices" value={device}
        onChange={next => { if (!capturing) { setSelecting(false); setDevice(next); } }} choices={[
          { value: 'desktop', label: 'Desktop preview', hint: 'Desktop · ' + previewSizes.desktop.width + ' × ' + previewSizes.desktop.height, icon: <Monitor size={14} aria-hidden="true" /> },
          { value: 'mobile', label: 'Mobile preview', hint: 'Mobile · ' + previewSizes.mobile.width + ' × ' + previewSizes.mobile.height, icon: <Smartphone size={14} aria-hidden="true" /> },
        ]} />
      {pickerAvailable && <Button variant="ghost" size="sm" className="preview-icon" aria-label="Select element" title="Select element" aria-pressed={selecting}
        disabled={!running || checking || !!feedback} onClick={() => { setSelecting(value => !value); setSent(false); setError(''); }}>
        <MousePointer2 size={15} aria-hidden="true" />
      </Button>}
    </div>}
    {(error || status?.error) && <p className="activity-error live-preview-error" role="status">{error || status?.error}</p>}
    {(selecting || capturing) && running && <p className="preview-picker-instruction" role="status">
      {capturing ? 'Capturing selection…' : 'Click an element in the preview. Press Esc to cancel.'}
    </p>}
    {running && navigation.frameUrl ? <PreviewViewport key={status.url} url={navigation.frameUrl} revision={revision} device={device} selecting={visible && selecting}
      selected={feedback?.device === device && feedback.revision === revision && feedback.url === navigation.url ? feedback.element.rect : undefined}
      onNavigate={observeRoute} onSelect={(element, crop) => void capture(element, crop)} onCancel={() => setSelecting(false)} onError={setError} /> :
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
    {status?.logs && <details className="live-preview-logs"><summary><Terminal size={14} aria-hidden="true" /> Session server logs</summary><pre>{status.logs}</pre></details>}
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
