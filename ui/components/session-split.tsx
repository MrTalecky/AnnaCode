import { FolderOpen, GripVertical, X } from 'lucide-react';
import { useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode } from 'react';
import { chatActivityAt, folderName, type Chat } from '../sessions';
import type { ProjectActivity } from './project-catalog';
import { Button } from './arc/button/button';
import { Dialog, DialogContent } from './arc/dialog/dialog';
import { Input } from './arc/input/input';

export type SplitPair = { primary: string; secondary: string };
export const splitPairKey = 'annacode/open-session-split';
const layoutKey = 'annacode/session-split-layout';
const min = 30;
const max = 70;

export function readSplitPair(): SplitPair | undefined {
  try {
    const saved = JSON.parse(localStorage.getItem(splitPairKey) ?? 'null');
    if (typeof saved?.primary === 'string' && typeof saved.secondary === 'string' && saved.primary !== saved.secondary) return saved;
  } catch { /* An invalid preference leaves Split-screen closed. */ }
}

function readLayout() {
  try {
    const saved = JSON.parse(localStorage.getItem(layoutKey) ?? 'null');
    if (typeof saved?.ratio === 'number' && saved.ratio >= min && saved.ratio <= max)
      return { ratio: saved.ratio, swapped: saved.swapped === true };
  } catch { /* A missing preference starts with two equal panes. */ }
  return { ratio: 50, swapped: false };
}

export function SessionSplitPicker({ primary, chats, activity, onSelect, onClose }: {
  primary: Chat; chats: Chat[]; activity: ProjectActivity; onSelect: (id: string) => void; onClose: () => void;
}) {
  const [query, setQuery] = useState('');
  const filter = query.trim().toLocaleLowerCase();
  const choices = chats.filter(chat => chat.mode === 'code' && !chat.archived && chat.id !== primary.id)
    .map(chat => ({ chat, project: chat.folder ? activity[chat.folder]?.name || folderName(chat.folder) : 'No project' }))
    .filter(({ chat, project }) => `${chat.title} ${project} ${chat.folder ?? ''}`.toLocaleLowerCase().includes(filter))
    .sort((a, b) => chatActivityAt(b.chat) - chatActivityAt(a.chat));

  return <Dialog open onOpenChange={open => { if (!open) onClose(); }}>
    <DialogContent title="Open in Split-screen" description={`Choose a Code session to open beside ${primary.title}.`}>
      <form className="session-split-picker" onSubmit={event => {
        event.preventDefault();
        if (choices[0]) onSelect(choices[0].chat.id);
      }}>
        <Input autoFocus label="Find a Code session" value={query} onChange={event => setQuery(event.currentTarget.value)} />
        <ul aria-label="Code sessions for Split-screen">
          {choices.map(({ chat, project }) => <li key={chat.id}>
            <Button type="button" variant="ghost" onClick={() => onSelect(chat.id)}>
              <FolderOpen size={16} aria-hidden="true" /><span><strong>{chat.title}</strong><small>{project}</small></span>
            </Button>
          </li>)}
        </ul>
        {!choices.length && <p className="changes-meta" role="status">{filter ? 'No matching Code sessions.' : 'No other Code sessions are available.'}</p>}
      </form>
    </DialogContent>
  </Dialog>;
}

type Pane = { chat: Chat; project?: string; content: ReactNode };

export function SessionLayout({ primary, secondary, onClose, dropRevision, activeId, onActivate }: {
  activeId: string; onActivate: (chat: Chat) => void;
  dropRevision?: number;
  primary: Pane; secondary?: Pane; onClose: (keep: Chat) => void;
}) {
  const box = useRef<HTMLElement>(null);
  const [layout, setLayout] = useState(readLayout);
  const [stacked, setStacked] = useState(false);
  const [dragging, setDragging] = useState(false);
  const pointer = useRef<{ x: number; y: number; moved: boolean } | undefined>(undefined);
  useLayoutEffect(() => {
    const node = box.current;
    // Single Code panes use the same threshold for the compact composer.
    if (!node) return;
    let narrow = node.clientWidth < 630;
    setStacked(narrow);
    const observer = new ResizeObserver(([entry]) => {
      const next = entry.contentRect.width < 630;
      if (next === narrow) return;
      narrow = next;
      setStacked(next);
    });
    observer.observe(node);
    return () => observer.disconnect();
  }, []);

  function apply(next: typeof layout) {
    if (next.ratio === layout.ratio && next.swapped === layout.swapped) return;
    setLayout(next);
    try { localStorage.setItem(layoutKey, JSON.stringify(next)); } catch { /* Keep layout in memory. */ }
  }

  const previousDrop = useRef(dropRevision);
  useLayoutEffect(() => {
    const parent = box.current?.parentElement;
    if (!parent || !secondary) return;
    parent.style.setProperty('--first-track', layout.ratio + 'fr');
    parent.style.setProperty('--second-track', (100 - layout.ratio) + 'fr');
    if (previousDrop.current === dropRevision) return;
    previousDrop.current = dropRevision;
    if (layout.swapped) apply({ ...layout, swapped: false });
    if (document.documentElement.dataset.motion !== 'reduced' && !matchMedia('(prefers-reduced-motion: reduce)').matches) {
      box.current?.querySelector('[data-slot=secondary]')?.animate([
        { transform: 'translateX(24px)', opacity: 0 }, { transform: 'translateX(0)', opacity: 1 }
      ], { duration: 220, easing: 'cubic-bezier(.23,1,.32,1)' });
    }
  }, [dropRevision, layout, secondary?.chat.id]);

  function resize(value: number) {
    apply({ ...layout, ratio: Math.min(max, Math.max(min, Math.round(value))) });
  }

  function swap() { apply({ ...layout, swapped: !layout.swapped }); }

  const panes = [{ ...primary, index: 0 }, ...(secondary ? [{ ...secondary, index: 1 }] : [])];
  if (layout.swapped && secondary) panes.reverse();

  return <main className="session-layout" aria-label={secondary ? 'Code Split-screen' : undefined} ref={box}
    data-split={!!secondary || undefined} data-stacked={stacked || undefined} data-swapped={layout.swapped || undefined}
    data-dragging={dragging || undefined} style={{ '--split-first': `${layout.ratio}fr`, '--split-second': `${100 - layout.ratio}fr` } as CSSProperties}>
    {panes.map(({ index, ...pane }) => <div key={index} className="session-slot"
      data-active={secondary && activeId === pane.chat.id || undefined}
      onPointerDownCapture={() => onActivate(pane.chat)}
      onClickCapture={() => onActivate(pane.chat)}
      onFocusCapture={() => onActivate(pane.chat)}
      data-session-pane={pane.chat.id} data-slot={index === 0 ? 'primary' : 'secondary'}
      role={secondary ? 'region' : undefined} aria-label={secondary ? `Code session ${pane.chat.title}${pane.project ? ', ' + pane.project : ''}` : undefined}>
      {secondary && <header className="split-session-heading">
        <Button type="button" variant="ghost" size="sm" className="split-session-grip" aria-label={`Move ${pane.chat.title}`}
          title="Drag or click to swap the sessions" onPointerDown={event => {
            if (event.button !== 0) return;
            event.currentTarget.setPointerCapture(event.pointerId);
            pointer.current = { x: event.clientX, y: event.clientY, moved: false };
          }} onPointerMove={event => {
            const start = pointer.current;
            if (!start || !event.currentTarget.hasPointerCapture(event.pointerId)) return;
            if (Math.hypot(event.clientX - start.x, event.clientY - start.y) >= 5) { start.moved = true; setDragging(true); }
          }} onPointerUp={event => {
            const start = pointer.current;
            if (!start?.moved) return;
            const area = box.current?.getBoundingClientRect();
            if (area && event.clientX >= area.left && event.clientX <= area.right && event.clientY >= area.top && event.clientY <= area.bottom) {
              const inSecond = stacked ? event.clientY - area.top > area.height * layout.ratio / 100
                : event.clientX - area.left > area.width * layout.ratio / 100;
              if (inSecond !== ((index === 1) !== layout.swapped)) swap();
            }
            setDragging(false);
          }} onLostPointerCapture={() => setDragging(false)} onClick={event => {
            if (event.detail === 0 || !pointer.current?.moved) swap();
            pointer.current = undefined;
          }}><GripVertical size={16} aria-hidden="true" /></Button>
        <div className="split-session-title">
          {pane.project && <span title={pane.chat.folder ?? undefined}><FolderOpen size={14} aria-hidden="true" /><span>{pane.project}</span></span>}
          <strong title={pane.chat.title}>{pane.chat.title}</strong>
        </div>
        <Button type="button" variant="ghost" size="sm" className="split-session-close" title="Close pane"
          aria-label={`Close ${pane.chat.title} pane`} onClick={() => onClose(index === 0 ? secondary.chat : primary.chat)}>
          <X size={15} aria-hidden="true" />
        </Button>
      </header>}
      {pane.content}
    </div>)}
    {secondary && <div role="separator" tabIndex={0} className="session-split-divider" aria-label="Resize Code sessions"
      aria-orientation={stacked ? 'horizontal' : 'vertical'} aria-valuemin={min} aria-valuemax={max} aria-valuenow={layout.ratio}
      onPointerDown={event => {
        if (event.button !== 0) return;
        event.preventDefault();
        event.currentTarget.focus({ preventScroll: true });
        event.currentTarget.setPointerCapture(event.pointerId);
      }} onPointerMove={event => {
        if (!event.currentTarget.hasPointerCapture(event.pointerId)) return;
        const area = box.current?.getBoundingClientRect();
        const center = box.current?.parentElement?.querySelector(':scope > .workspace-dock');
        if (area && center && center.getBoundingClientRect().right < area.right - 1 && !stacked) {
          resize(100 * (event.clientX - area.left) / (area.width - center.clientWidth));
          return;
        }
        if (area) resize(100 * (stacked ? (event.clientY - area.top) / area.height : (event.clientX - area.left) / area.width));
      }} onKeyDown={event => {
        const previous = stacked ? 'ArrowUp' : 'ArrowLeft';
        const next = stacked ? 'ArrowDown' : 'ArrowRight';
        if (![previous, next, 'Home', 'End'].includes(event.key)) return;
        event.preventDefault();
        resize(event.key === 'Home' ? min : event.key === 'End' ? max : layout.ratio + (event.key === previous ? -5 : 5));
      }} />}
  </main>;
}
