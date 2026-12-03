import { ExternalLink, FileText, Globe, Maximize2, Minimize2, MonitorPlay, Plus, X } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { openMessageLink, previewArtifact } from '../desktop';
import type { BrowserPageEntry } from '../sessions';
import { Button } from './arc/button/button';

function hostname(url: string) {
  try { return new URL(url).hostname; } catch { return url; }
}

function PageImage({ sessionId, screenshot, full }: { sessionId: string; screenshot: string | null; full?: boolean }) {
  const [data, setData] = useState<string>();
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    if (!screenshot) return;
    let active = true;
    void previewArtifact({ project: `chat:${sessionId}`, path: screenshot }).then(result => {
      if (!active) return;
      if (result.kind === 'media' && result.media_type === 'image/png') setData('data:image/png;base64,' + result.data);
      else setFailed(true);
    }).catch(() => { if (active) setFailed(true); });
    return () => { active = false; };
  }, [sessionId, screenshot]);
  return data && !failed
    ? <img src={data} alt={full ? 'Screenshot captured by the browser' : ''} decoding="async" onError={() => setFailed(true)} />
    : <span className="browser-page-placeholder"><Globe size={full ? 34 : 24} aria-hidden="true" />
      {full && <span>{screenshot && !failed ? 'Loading screenshot…' : 'No screenshot was returned for this page.'}</span>}</span>;
}

export function BrowserPageCard({ page, sessionId, onOpen, selected }: {
  page: BrowserPageEntry; sessionId: string; onOpen: () => void; selected: boolean;
}) {
  return <button id={`browser-card-${page.id}`} type="button" className="browser-page-card" onClick={onOpen} aria-pressed={selected}
    aria-label={`Open browser preview for ${page.title}`}>
    <span className="browser-page-thumb"><PageImage key={page.screenshot} screenshot={page.screenshot} sessionId={sessionId} /></span>
    <span className="browser-page-copy"><strong>{page.title}</strong><small>{hostname(page.url)}</small></span>
    <Globe size={17} aria-hidden="true" />
  </button>;
}

export type LiveBrowserTab = { id: string; initialUrl: string | null; title: string; currentUrl?: string };

export function PreviewTabs({ pages, web, selected, artifact, live, onSelect, onNew, onClose }: {
  pages: BrowserPageEntry[]; web: LiveBrowserTab[]; selected: string; artifact?: string; live: boolean;
  onSelect: (id: string) => void; onNew?: () => void; onClose: (id: string) => void;
}) {
  return <nav className="browser-tabs" aria-label="Preview tabs">
    {artifact && <button type="button" aria-pressed={selected === 'artifact'} onClick={() => onSelect('artifact')} title={artifact}>
      <FileText size={15} aria-hidden="true" /><span>{artifact}</span></button>}
    {live && <button type="button" aria-pressed={selected === 'live'} onClick={() => onSelect('live')}>
      <MonitorPlay size={15} aria-hidden="true" /><span>Live app</span></button>}
    {pages.map(page => <div className="live-browser-tab" key={page.id} data-selected={selected === page.id || undefined}>
      <button type="button" aria-pressed={selected === page.id}
        onClick={() => onSelect(page.id)} title={page.title}><Globe size={15} aria-hidden="true" /><span>{page.title}</span></button>
      <button className="live-browser-tab-close" type="button" aria-label={`Close tab ${page.title}`} title="Close tab"
        onClick={() => onClose(page.id)}><X size={14} aria-hidden="true" /></button>
    </div>)}
    {web.map(tab => <div className="live-browser-tab" key={tab.id} data-selected={selected === tab.id || undefined}>
      <button type="button" aria-pressed={selected === tab.id}
        onClick={() => onSelect(tab.id)} title={tab.currentUrl ?? tab.title}><Globe size={15} aria-hidden="true" /><span>{tab.title}</span></button>
      <button className="live-browser-tab-close" type="button" aria-label={`Close tab ${tab.title}`} title="Close tab"
        onClick={() => onClose(tab.id)}><X size={14} aria-hidden="true" /></button>
    </div>)}
    {onNew && <button className="live-browser-new-tab" type="button" aria-label="New browser tab" title="New browser tab" onClick={onNew}>
      <Plus size={16} aria-hidden="true" /></button>}
  </nav>;
}

export function BrowserPagePanel({ page, sessionId, focusOnOpen, onLive, onClose }: {
  page: BrowserPageEntry; sessionId: string; focusOnOpen: boolean; onLive?: () => void; onClose: () => void;
}) {
  const [error, setError] = useState('');
  const [expanded, setExpanded] = useState(false);
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => { if (focusOnOpen) heading.current?.focus({ preventScroll: true }); }, [focusOnOpen]);
  return <section className="browser-page-panel" aria-label="Browser page preview" data-expanded={expanded || undefined}
    onKeyDown={event => {
      if (event.key !== 'Escape') return;
      event.preventDefault();
      if (expanded) setExpanded(false);
      else onClose();
    }}>
    <header className="changes-heading">
      <h2 tabIndex={-1} ref={heading} title={page.title}>{page.title}</h2>
      <Button size="sm" variant="ghost" aria-label={expanded ? 'Exit full screen' : 'Full screen'}
        onClick={() => setExpanded(current => !current)}>{expanded ? <Minimize2 size={16} /> : <Maximize2 size={16} />}</Button>
      <Button size="sm" variant="ghost" aria-label="Close browser preview" onClick={onClose}><X size={17} /></Button>
    </header>
    <div className="browser-address">
      <Globe size={15} aria-hidden="true" /><span title={page.url}>{page.url}</span>
      {onLive && <Button size="sm" variant="secondary" onClick={onLive}>Open live page</Button>}
      <Button size="sm" variant="ghost" aria-label="Open page in system browser" title="Open in system browser"
        onClick={() => void openMessageLink(page.url).catch(problem => setError(String(problem)))}>
        <ExternalLink size={16} />
      </Button>
    </div>
    {error && <p className="activity-error" role="alert">{error}</p>}
    <div className="browser-page-canvas"><PageImage key={page.screenshot} screenshot={page.screenshot} sessionId={sessionId} full /></div>
  </section>;
}
