import * as Menu from '@radix-ui/react-dropdown-menu';
import { GripVertical, ListTree, PanelTop, Terminal, X } from 'lucide-react';
import { useEffect, useRef, useState, type PointerEvent, type ReactNode } from 'react';
import { Button } from './arc/button/button';

const names = { files: 'Project tree', git: 'Git', terminal: 'Terminal', reader: 'File reader', browser: 'Browser', sideChat: 'Side chat' };
export type DockPane = keyof typeof names;
const panes = Object.keys(names) as DockPane[];
type Column = 0 | 1;
type Layout = { columns: [DockPane[], DockPane[]]; weights: Record<DockPane, number>; split: number };
const storageKey = 'annacode/workspace-layout/v1';
const initial: Layout = {
  columns: [['files', 'git', 'terminal'], ['reader', 'browser', 'sideChat']],
  weights: { files: 1, git: 1, terminal: 1, reader: 1, browser: 1, sideChat: 1 }, split: .30,
};

function readLayout(): Layout {
  try {
    const saved = JSON.parse(localStorage.getItem(storageKey) ?? 'null') as Layout | null;
    if (saved?.columns?.length === 2 && !saved.columns.flat().includes('sideChat')) {
      saved.columns[1].push('sideChat');
      saved.weights.sideChat = 1;
    }
    if (saved && saved.columns.length === 2 && saved.columns.flat().length === panes.length
      && panes.every(pane => saved.columns.flat().filter(id => id === pane).length === 1
        && Number.isFinite(saved.weights[pane]) && saved.weights[pane] > 0)
      && saved.split >= .25 && saved.split <= .75) return saved;
    const former = JSON.parse(localStorage.getItem('annacode/workspace-pane-sizes/v1') ?? 'null');
    if (former && initial.columns[0].every(pane => Number.isFinite(former[pane]) && former[pane] > 0))
      return { ...initial, weights: { ...initial.weights, files: former.files, git: former.git, terminal: former.terminal } };
  } catch { /* Missing or unusable preferences use the default layout. */ }
  return initial;
}

type Drop = { column: Column; before?: DockPane };
const clamp = (value: number, min: number, max: number) => Math.min(max, Math.max(min, value));
function capture(event: PointerEvent<HTMLElement>) {
  if (event.button !== 0) return false;
  event.preventDefault();
  event.currentTarget.focus({ preventScroll: true });
  event.currentTarget.setPointerCapture(event.pointerId);
  return true;
}

export function WorkspaceDock({ content, onClose, readerPath }: {
  content: Partial<Record<DockPane, ReactNode>>; onClose?: Partial<Record<DockPane, () => void>>; readerPath?: string;
}) {
  const root = useRef<HTMLDivElement>(null);
  const [layout, setLayout] = useState(readLayout);
  const [moving, setMoving] = useState<DockPane>();
  const [target, setTarget] = useState<Drop>();
  const [layoutMenu, setLayoutMenu] = useState<DockPane>();
  const visible = layout.columns.map(col => col.filter(pane => content[pane] != null));
  const split = visible.every(col => col.length);
  const [compact, setCompact] = useState(() => matchMedia('(max-width: 830px)').matches);
  const [selectedPane, setSelectedPane] = useState<DockPane>();
  const openPanes = visible.flat();
  const activePane = selectedPane && openPanes.includes(selectedPane)
    ? selectedPane : openPanes.includes('git') ? 'git' : openPanes[0];
  useEffect(() => {
    if (readerPath) setSelectedPane('reader');
  }, [readerPath]);

  useEffect(() => {
    const query = matchMedia('(max-width: 830px)');
    const update = () => setCompact(query.matches);
    query.addEventListener('change', update);
    update();
    return () => query.removeEventListener('change', update);
  }, []);

  const bounds = (pane: DockPane) => root.current?.querySelector<HTMLElement>('[data-dock-pane="' + pane + '"]')?.getBoundingClientRect();

  function save(next: Layout) {
    setLayout(next);
    try { localStorage.setItem(storageKey, JSON.stringify(next)); } catch { /* Keep the current layout in memory. */ }
  }

  function locate(pane: DockPane, x: number, y: number): Drop | undefined {
    const box = root.current!.getBoundingClientRect();
    if (x < box.left || x > box.right || y < box.top || y > box.bottom) return;
    const column: Column = x - box.left < box.width * (split ? layout.split : .5) ? 0 : 1;
    return { column, before: visible[column].find(id => {
      const area = bounds(id);
      return id !== pane && area && y < area.top + area.height / 2;
    }) };
  }

  function move(pane: DockPane, drop: Drop) {
    const columns = layout.columns.map(col => col.filter(id => id !== pane)) as Layout['columns'];
    const column = columns[drop.column];
    column.splice(drop.before ? column.indexOf(drop.before) : column.length, 0, pane);
    save({ ...layout, columns });
  }

  function shift(pane: DockPane, key: string) {
    const column: Column = layout.columns[0].includes(pane) ? 0 : 1;
    const list = visible[column];
    const index = list.indexOf(pane);
    if (key === 'ArrowLeft' || key === 'ArrowRight') {
      const next = key === 'ArrowLeft' ? 0 : 1;
      if (column !== next) move(pane, { column: next });
    } else if (key === 'ArrowUp' && index > 0) move(pane, { column, before: list[index - 1] });
    else if (key === 'ArrowDown' && index < list.length - 1) move(pane, { column, before: list[index + 2] });
  }

  function resize(above: DockPane, below: DockPane, y: number) {
    const first = bounds(above);
    const second = bounds(below);
    if (!first || !second) return;
    const total = first.height + second.height;
    const min = Math.min(88, total * .33);
    const upper = clamp(y - first.top, min, total - min);
    const combined = layout.weights[above] + layout.weights[below];
    const weight = combined * upper / total;
    save({ ...layout, weights: { ...layout.weights, [above]: weight, [below]: combined - weight } });
  }

  function resizeColumns(x: number) {
    const area = root.current!.getBoundingClientRect();
    save({ ...layout, split: clamp((x - area.left) / area.width, .25, .75) });
  }

  const positions = new Map<DockPane, { left: number; width: number; top: number; height: number; next?: DockPane }>();
  visible.forEach((column, i) => {
    const total = column.reduce((sum, pane) => sum + layout.weights[pane], 0);
    let top = 0;
    column.forEach((pane, row) => {
      const height = 100 * layout.weights[pane] / total;
      positions.set(pane, { top, height, left: split && i === 1 ? layout.split * 100 : 0,
        width: split ? 100 * (i === 0 ? layout.split : 1 - layout.split) : 100, next: column[row + 1] });
      top += height;
    });
  });
  const pointer = useRef<{ x: number; y: number } | null>(null);
  return <>
    {compact && openPanes.length > 1 && <nav className="dock-compact-switcher" aria-label="Workspace panes">
      {openPanes.map(pane => <Button key={pane} type="button" size="sm" variant="ghost"
        aria-pressed={pane === activePane} onClick={() => setSelectedPane(pane)}>
        {pane === 'files' ? 'Files' : pane === 'git' ? 'Changes' : names[pane]}
      </Button>)}
    </nav>}
    <div ref={root} className="dock-grid" data-compact={compact || undefined} data-dock-moving={moving || undefined}>
    {panes.map(pane => {
      const item = positions.get(pane);
      if (!item) return null;
      const { left, width, top, height, next } = item;
      const column: Column = layout.columns[0].includes(pane) ? 0 : 1;
      const previous = visible[column][visible[column].indexOf(pane) - 1];
      const close = onClose?.[pane];
      return <section key={pane} className="dock-tile" data-dock-pane={pane} hidden={compact && pane !== activePane} aria-label={pane === 'sideChat' ? 'Code side chat' : undefined} style={compact ? undefined : {
        left: left + '%', width: width + '%', top: top + '%', height: height + '%',
      }}>
        <header className="dock-tile-heading">
        <button type="button" className="dock-grip" title="Drag to arrange. Arrow keys move this panel."
          aria-label={'Move ' + names[pane]}
          onPointerDown={event => {
            if (capture(event)) pointer.current = { x: event.clientX, y: event.clientY };
          }} onPointerMove={event => {
            const start = pointer.current;
            if (!event.currentTarget.hasPointerCapture(event.pointerId) || !start
              || Math.hypot(event.clientX - start.x, event.clientY - start.y) < 5 && !moving) return;
            setMoving(pane);
            setTarget(locate(pane, event.clientX, event.clientY));
          }} onPointerUp={event => {
            const drop = moving && locate(pane, event.clientX, event.clientY);
            if (drop) move(pane, drop);
            pointer.current = null; setMoving(undefined); setTarget(undefined);
          }} onLostPointerCapture={() => { pointer.current = null; setMoving(undefined); setTarget(undefined); }}
          onKeyDown={event => {
            if (!['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'].includes(event.key)) return;
            event.preventDefault(); shift(pane, event.key);
          }}><GripVertical size={13} aria-hidden="true" />{pane === 'terminal' && <Terminal size={14} aria-hidden="true" />}
          {pane === 'files' && <ListTree size={14} aria-hidden="true" />}
          <span>{pane === 'files' ? 'Files' : names[pane]}</span></button>
        {close && <>
          <Menu.Root open={layoutMenu === pane} onOpenChange={open => setLayoutMenu(open ? pane : undefined)}>
            <Menu.Trigger asChild><Button type="button" size="sm" variant="ghost" className="dock-pane-action"
              aria-label={`${names[pane]} layout`} title="Panel layout" onClick={event => {
                // Accessibility activation can dispatch a click without a preceding pointer event.
                if (event.detail === 0) setLayoutMenu(pane);
              }}><PanelTop size={14} aria-hidden="true" /></Button></Menu.Trigger>
            <Menu.Portal><Menu.Content className="chat-context" align="end" sideOffset={4}>
              <Menu.Item className="chat-context-item" disabled={column === 0} onSelect={() => shift(pane, 'ArrowLeft')}>Move to left column</Menu.Item>
              <Menu.Item className="chat-context-item" disabled={column === 1} onSelect={() => shift(pane, 'ArrowRight')}>Move to right column</Menu.Item>
              <Menu.Item className="chat-context-item" disabled={!previous} onSelect={() => shift(pane, 'ArrowUp')}>Move up</Menu.Item>
              <Menu.Item className="chat-context-item" disabled={!next} onSelect={() => shift(pane, 'ArrowDown')}>Move down</Menu.Item>
            </Menu.Content></Menu.Portal>
          </Menu.Root>
          <Button type="button" size="sm" variant="ghost" className="dock-pane-action" aria-label={`Close ${names[pane].toLowerCase()}`}
            title={`Close ${names[pane].toLowerCase()}`} onClick={close}><X size={15} aria-hidden="true" /></Button>
        </>}
        </header>
        <div className="dock-tile-content">{content[pane]}</div>
        {next && <div role="separator" aria-label={'Resize ' + pane + ' and ' + next} aria-orientation="horizontal"
          aria-valuenow={Math.round(100 * layout.weights[pane] / (layout.weights[pane] + layout.weights[next]))}
          tabIndex={0} className="dock-edge dock-edge-row" onPointerDown={capture}
          onPointerMove={event => {
            if (event.currentTarget.hasPointerCapture(event.pointerId)) resize(pane, next, event.clientY);
          }} onKeyDown={event => {
            if (event.key !== 'ArrowUp' && event.key !== 'ArrowDown') return;
            event.preventDefault();
            resize(pane, next, bounds(pane)!.bottom + (event.key === 'ArrowUp' ? -24 : 24));
          }}/>}
      </section>;
    })}
    {split && <div role="separator" aria-label="Workspace columns" aria-orientation="vertical" aria-valuenow={Math.round(layout.split * 100)}
      style={{ left: layout.split * 100 + '%' }} tabIndex={0} className="dock-edge dock-edge-column" onPointerDown={capture}
      onPointerMove={event => { if (event.currentTarget.hasPointerCapture(event.pointerId)) resizeColumns(event.clientX); }}
      onKeyDown={event => {
        if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return;
        event.preventDefault(); resizeColumns(event.currentTarget.getBoundingClientRect().left + 4 + (event.key === 'ArrowLeft' ? -24 : 24));
      }}/>}
    {target && <div className="dock-drop-marker" style={{
      left: split && target.column === 1 ? layout.split * 100 + '%' : split || target.column === 0 ? '0%' : '50%',
      width: split ? 100 * (target.column === 0 ? layout.split : 1 - layout.split) + '%' : '50%',
      top: target.before ? positions.get(target.before)?.top + '%' : visible[target.column].length ? 'calc(100% - 3px)' : '0%',
    }}/>}
    </div>
  </>;
}
