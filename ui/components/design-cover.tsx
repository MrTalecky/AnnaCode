import { useEffect, useRef, useState } from 'react';
import { previewArtifact, type Artifact } from '../desktop';
import { layoutDiagram } from '../diagram-layout';
import { diagramSnapshot } from '../diagram-svg';
import { visualImageUrl, visualSnapshot } from '../visual-export';
import type { Chat } from '../sessions';
import { thumbnailHtml, type Rules } from './design-document';

type Cover = { html: string } | { image: string; contain?: boolean } | { text: string };
type ProjectPreview = {
  activePage?: string;
  copies?: Artifact[];
  marks: { text?: string; points: [number, number][] }[];
};

async function fromFile(file: Artifact, id: string, edits: (storage: string) => Rules): Promise<Cover | undefined> {
  if (/\.html?$/i.test(file.path)) {
    const html = await thumbnailHtml(file, id, edits);
    return html ? { html } : undefined;
  }
  if (!/\.(png|jpe?g|gif|webp|docs|md|txt)$/i.test(file.path)) return;
  const data = await previewArtifact(file);
  if (data.kind === 'media' && /^image\/(png|jpeg|gif|webp)$/.test(data.media_type))
    return { image: 'data:' + data.media_type + ';base64,' + data.data };
  if (data.kind === 'editable_document') {
    const section = data.document.sections[0];
    if (section) return { text: (section.heading + '\n' + section.body).slice(0, 360) };
  }
  if (data.kind === 'text' && data.content.trim()) return { text: data.content.trim().slice(0, 360) };
}

async function coverFor(chat: Chat, project: ProjectPreview, edits: (storage: string) => Rules, signal: AbortSignal) {
  const entries = [...chat.entries].reverse();
  const files = [...(project.copies ?? []), ...entries.flatMap(e => e.kind === 'artifact' ? [e.file] : [])];
  if (chat.artifactPreview) files.unshift(chat.artifactPreview);
  const preferred = files.find(file => file.path === project.activePage);
  if (preferred) files.unshift(preferred);
  const seen = new Set<string>();
  for (const file of files) {
    if (signal.aborted) return;
    if (seen.has(file.path)) continue;
    seen.add(file.path);
    const cover = await fromFile(file, chat.id, edits).catch(() => undefined);
    if (cover) return cover;
  }
  for (const entry of entries) {
    if (signal.aborted) return;
    if (entry.kind !== 'chat-card') continue;
    const card = entry.card;
    if (card.kind === 'diagram' || card.kind === 'chart') {
      const snapshot = card.kind === 'diagram' ? diagramSnapshot(await layoutDiagram(card), null) : visualSnapshot(card, 0);
      return { image: visualImageUrl(snapshot), contain: true };
    }
  }
}

export function DesignCover({ chat, project, edits }: {
  chat: Chat; project: ProjectPreview; edits: (storage: string) => Rules;
}) {
  const root = useRef<HTMLSpanElement>(null);
  const [cover, setCover] = useState<Cover>();
  const [width, setWidth] = useState(0);
  useEffect(() => {
    const node = root.current!;
    const controller = new AbortController();
    const observer = new IntersectionObserver(([entry]) => {
      if (!entry.isIntersecting) return;
      observer.disconnect();
      void coverFor(chat, project, edits, controller.signal).then(result => {
        if (!controller.signal.aborted) setCover(result);
      }).catch(() => { /* Keep the sketch or title if the visual cannot be rendered. */ });
    });
    observer.observe(node);
    const size = new ResizeObserver(([entry]) => setWidth(entry.contentRect.width));
    size.observe(node);
    return () => { controller.abort(); observer.disconnect(); size.disconnect(); };
  }, [chat, project, edits]);

  const hue = [...chat.id].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 360, 0);
  return <span className="ds-cover" ref={root} aria-hidden="true" inert style={{ backgroundColor: 'hsl(' + hue + ' 38% 89%)' }}>
    {cover && 'html' in cover ? (
      <iframe title="Design preview" sandbox="" tabIndex={-1} srcDoc={cover.html} style={{ transform: 'scale(' + width / 1024 + ')' }} />
    ) : cover && 'image' in cover ? (
      <img src={cover.image} alt="" style={{ objectFit: cover.contain ? 'contain' : 'cover' }} />
    ) : cover && 'text' in cover ? (
      <span className="ds-cover-paper">{cover.text}</span>
    ) : project.marks.length ? (
      <svg viewBox="0 0 1000 700">
        {project.marks.map((mark, i) => mark.text && mark.points.length ?
          <text key={i} x={mark.points[0][0]} y={mark.points[0][1]} fontSize="26" fill="currentColor">{mark.text}</text> :
          <polyline key={i} points={mark.points.join(' ')} stroke="currentColor" strokeWidth="5" strokeLinecap="round" fill="none" />)}
      </svg>
    ) : <span className="ds-cover-type" style={{ color: 'hsl(' + hue + ' 35% 29%)' }}>{chat.title.slice(0, 80)}</span>}
  </span>;
}
