import { ArrowLeft, ArrowRight, ExternalLink, Globe, Maximize2, Minimize2, RotateCw, Square, X } from 'lucide-react';
import { useEffect, useEffectEvent, useRef, useState } from 'react';
import { actOnBrowser, openMessageLink, updateBrowserSurface, type LiveBrowserAction, type LiveBrowserStatus } from '../desktop';
import type { LiveBrowserTab } from './browser-pages';
import { Button } from './arc/button/button';

export const nativeViewOverlays = '[role="dialog"][data-state="open"], [role="alertdialog"][data-state="open"], [role="menu"][data-state="open"], [role="listbox"][data-state="open"], [role="dialog"][aria-modal="true"], [data-dock-moving]';

function typedAddress(input: string) {
  const value = input.trim();
  if (!value) return null;
  const candidate = /^(?:localhost|\d+\.\d+\.\d+\.\d+)(?=[:/]|$)/i.test(value)
    ? 'http://' + value : /^[a-z][a-z\d+.-]*:/i.test(value) ? value : 'https://' + value;
  try {
    const url = new URL(candidate);
    if (['http:', 'https:'].includes(url.protocol) && !url.username && !url.password) return url.href;
  } catch { /* The address stays editable for correction. */ }
  return null;
}

export function LiveBrowserPanel({ tab, focusAddress, onClose, onTabStatus, onNewTab }: {
  tab: LiveBrowserTab; focusAddress: boolean; onClose: () => void;
  onTabStatus: (status: LiveBrowserStatus) => void; onNewTab: (url: string) => void;
}) {
  const frame = useRef<HTMLDivElement>(null);
  const addressField = useRef<HTMLInputElement>(null);
  const [address, setAddress] = useState(tab.currentUrl ?? tab.initialUrl ?? '');
  const [editing, setEditing] = useState(false);
  const [status, setStatus] = useState<LiveBrowserStatus>();
  const [error, setError] = useState('');
  const [expanded, setExpanded] = useState(false);
  const current = useRef(true);
  const { id, initialUrl } = tab;

  const receive = useEffectEvent((next: LiveBrowserStatus) => {
    setStatus(next);
    onTabStatus(next);
    if (next.new_tab_url) onNewTab(next.new_tab_url);
    if (!editing && next.url) setAddress(next.url);
  });

  useEffect(() => {
    if (focusAddress) addressField.current?.focus({ preventScroll: true });
  }, [focusAddress]);

  useEffect(() => {
    const element = frame.current;
    if (!element) return;
    current.current = true;
    let active = true;
    let inFlight = false;
    let covered = false;
    let scheduled = 0;

    function sync() {
      if (!active || inFlight) return;
      const { x, y, width, height } = element!.getBoundingClientRect();
      const visible = width >= 4 && height >= 4 && !document.hidden && !document.querySelector(nativeViewOverlays);
      if (!visible && covered) return;
      covered = !visible;
      inFlight = true;
      void updateBrowserSurface(visible ? { id, initial_url: initialUrl, frame: { x, y, width, height } } : null)
        .then(next => { if (active && next) receive(next); })
        .catch(problem => { if (active) setError(String(problem)); })
        .finally(() => { inFlight = false; });
    }

    function schedule() {
      if (scheduled) return;
      scheduled = window.requestAnimationFrame(() => { scheduled = 0; sync(); });
    }
    const resize = new ResizeObserver(schedule);
    resize.observe(element);
    const overlayChanges = new MutationObserver(schedule);
    overlayChanges.observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ['data-state', 'aria-modal', 'data-dock-moving'] });
    window.addEventListener('resize', schedule);
    document.addEventListener('visibilitychange', schedule);
    const timer = window.setInterval(sync, 350);
    sync();
    return () => {
      active = false;
      current.current = false;
      resize.disconnect();
      overlayChanges.disconnect();
      window.removeEventListener('resize', schedule);
      document.removeEventListener('visibilitychange', schedule);
      window.clearInterval(timer);
      window.cancelAnimationFrame(scheduled);
      void updateBrowserSurface(null).catch(() => {});
    };
  }, [id, initialUrl]);

  function perform(action: LiveBrowserAction) {
    setError('');
    void actOnBrowser(id, action).then(next => {
      if (!current.current || !next) return;
      setStatus(next);
      onTabStatus(next);
      if (next.new_tab_url) onNewTab(next.new_tab_url);
      if (next.url && action.type !== 'navigate' && !editing) setAddress(next.url);
    }).catch(problem => { if (current.current) setError(String(problem)); });
  }

  function navigate() {
    const url = typedAddress(address);
    if (!url) { setError('Enter an HTTP or HTTPS address.'); return; }
    setEditing(false);
    addressField.current?.blur();
    setAddress(url);
    perform({ type: 'navigate', url });
  }

  return <section className="browser-page-panel live-browser-panel" aria-label="Live browser" data-expanded={expanded || undefined}
    onKeyDown={event => {
      if (event.key !== 'Escape') return;
      event.preventDefault();
      if (expanded) setExpanded(false);
      else if (status?.loading) perform({ type: 'stop' });
    }}>
    <header className="live-browser-controls">
      <Button size="sm" variant="ghost" aria-label="Browser back" title="Back"
        disabled={!status?.can_go_back} onClick={() => perform({ type: 'back' })}><ArrowLeft size={16} /></Button>
      <Button size="sm" variant="ghost" aria-label="Browser forward" title="Forward"
        disabled={!status?.can_go_forward} onClick={() => perform({ type: 'forward' })}><ArrowRight size={16} /></Button>
      <Button size="sm" variant="ghost" aria-label={status?.loading ? 'Stop loading' : 'Reload page'}
        disabled={!status?.url && !status?.loading}
        onClick={() => perform({ type: status?.loading ? 'stop' : 'reload' })}>
        {status?.loading ? <Square size={14} /> : <RotateCw size={15} />}
      </Button>
      <form className="live-browser-address-form" onSubmit={event => { event.preventDefault(); navigate(); }}>
        <Globe size={15} aria-hidden="true" />
        <input ref={addressField} type="text" inputMode="url" aria-label="Website address" placeholder="Enter a website address"
          value={address} onChange={event => { setEditing(true); setAddress(event.currentTarget.value); }}
          onFocus={event => { setEditing(true); event.currentTarget.select(); }} onBlur={() => setEditing(false)}
          autoComplete="off" autoCorrect="off" spellCheck={false} />
      </form>
      <Button size="sm" variant="ghost" aria-label="Open page in system browser" title="Open in system browser" disabled={!status?.url}
        onClick={() => { if (status?.url) void openMessageLink(status.url).catch(problem => setError(String(problem))); }}>
        <ExternalLink size={16} />
      </Button>
      <Button size="sm" variant="ghost" aria-label={expanded ? 'Exit browser full screen' : 'Browser full screen'}
        onClick={() => setExpanded(current => !current)}>{expanded ? <Minimize2 size={16} /> : <Maximize2 size={16} />}</Button>
      <Button size="sm" variant="ghost" aria-label="Close browser panel" onClick={onClose}><X size={17} /></Button>
    </header>
    {(error || status?.error) && <p className="activity-error" role="alert">{error || status?.error}</p>}
    <div ref={frame} className="live-browser-frame" aria-label="Live webpage" />
  </section>;
}
