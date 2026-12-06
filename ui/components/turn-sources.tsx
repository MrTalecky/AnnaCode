import { FileText } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { TraceCollapsible, TraceCollapsibleContent, TraceCollapsibleTrigger } from './shadcn/trace';
import { MessageLink } from './markdown-reply';
import { fetchSourceIcon } from '../desktop';
import type { TraceStep } from '../activity-trace';

type Source = { url: URL; title: string; kind: 'Read' | 'Cited' | 'Search result' };

function collect(steps: TraceStep[]) {
  const sources = new Map<string, Source>();
  function add(link: unknown, title: unknown, kind: Source['kind']) {
    if (typeof link !== 'string') return;
    try {
      const url = new URL(link);
      if (url.protocol !== 'https:' || url.username || url.password) return;
      url.hash = '';
      const previous = sources.get(url.href);
      if (previous && kind === 'Search result') return;
      sources.set(url.href, { url, title: typeof title === 'string' && title || previous?.title || url.hostname + url.pathname,
        kind: previous?.kind === 'Read' ? 'Read' : kind });
    } catch { /* An invalid URL is not a source. */ }
  }
  for (const step of steps) {
    if (step.kind === 'web-citations') for (const citation of step.citations) add(citation.url, null, 'Cited');
    if (step.kind !== 'tool' || !step.result || (step.status && step.status !== 'succeeded')
      || !['web_read','web_search'].includes(step.name)) continue;
    try {
      const data = JSON.parse(step.result);
      if (step.name === 'web_read' && typeof data?.content === 'string') add(data.url, data.title, 'Read');
      if (step.name === 'web_search' && Array.isArray(data?.results))
        for (const hit of data.results) add(hit?.url, hit?.title, 'Search result');
    } catch { /* A truncated or failed tool response is not evidence. */ }
  }
  return [...sources.values()];
}

const icons = new Map<string, Promise<string | null>>();

function SiteIcon({ host }: { host: string }) {
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => {
    let active = true;
    let icon = icons.get(host);
    if (!icon) {
      if (icons.size >= 128) icons.delete(icons.keys().next().value!);
      icon = fetchSourceIcon(host).catch(() => null);
      icons.set(host, icon);
    }
    icon.then(value => { if (active) setSrc(value); });
    return () => { active = false; };
  }, [host]);
  return <span className="site-icon" aria-hidden="true">{src
    ? <img src={src} alt="" onError={() => setSrc(null)}/>
    : host.replace(/^www\./, '').slice(0, 1).toUpperCase()}</span>;
}

export function TurnSources({ steps, onProjectLink }: { steps: TraceStep[]; onProjectLink?: (path: string) => void }) {
  const sources = useMemo(() => collect(steps), [steps]);
  const files = [...new Set(steps.flatMap(step => step.kind === 'workspace-inspection' ? step.sources ?? [] : []))];
  const count = sources.length + files.length;
  if (!count) return null;
  const hosts = [...new Set(sources.map(item => item.url.hostname))];
  return <TraceCollapsible className="turn-sources">
    <TraceCollapsibleTrigger><span className="source-stack">{files.length > 0 && <FileText size={14} aria-hidden="true" />}{hosts.slice(0,4).map(host => <SiteIcon key={host} host={host}/>)}</span>
      {count} {count === 1 ? 'source' : 'sources'}</TraceCollapsibleTrigger>
    <TraceCollapsibleContent><ul>{sources.map(source => <li key={source.url.href}>
      <MessageLink href={source.url.href}>{source.title}</MessageLink> <small>{source.kind} · {source.url.hostname}</small>
    </li>)}{files.map(path => <li key={path}>
      <MessageLink href={path.split('/').map(encodeURIComponent).join('/')} onProjectLink={onProjectLink} showReference>{path}</MessageLink> <small>Excerpt read</small>
    </li>)}</ul></TraceCollapsibleContent>
  </TraceCollapsible>;
}
