import { useEffect, useRef, useState, type PointerEvent } from 'react';
import { Frame, Hand, Maximize, Minus, MousePointer2, Plus, Trash2, Undo2, Redo2 } from 'lucide-react';
import type { Artifact } from '../desktop';
import { layoutFor, renderDesign, type Rules } from './design-document';

type Box = { x: number; y: number; width: number; height: number };
type Item = Box & { id: string; name: string; page?: string };
type View = { x: number; y: number; zoom: number };
export type Board = { items: Item[]; view: View };
const initial: Board = { items: [], view: { x: 30, y: 100, zoom: 0.32 } };
const clamp = (zoom: number) => Math.max(0.05, Math.min(2, zoom));

function Thumbnail({ file, session, edits }: { file: Artifact; session: string; edits: (key: string) => Rules }) {
  const [doc, load] = useState('');
  const [error, fail] = useState('');
  useEffect(() => {
    let active = true;
    layoutFor(file, session)
      .then(({ body, storage }) => {
        if (active) load(renderDesign(body, edits(storage)));
      })
      .catch((e) => {
        if (active) fail(String(e));
      });
    return () => {
      active = false;
    };
  }, [file, session, edits]);
  return doc ? (
    <iframe sandbox="" tabIndex={-1} title={'Preview ' + file.path} srcDoc={doc} />
  ) : (
    <span>{error || 'Rendering…'}</span>
  );
}

type Gesture = {
  x: number;
  y: number;
  original: Board;
  kind: 'move' | 'resize' | 'pan' | 'create';
  item?: Item;
  pointer: number;
};

export function DesignBoard({
  files,
  session,
  board = initial,
  save,
  open,
  edits,
}: {
  files: Artifact[];
  session: string;
  board?: Board;
  save: (b: Board) => void;
  open: (path: string) => void;
  edits: (key: string) => Rules;
}) {
  const [undo, setUndo] = useState<Item[][]>([]);
  const [redo, setRedo] = useState<Item[][]>([]);
  function commit(next: Board) {
    if (next.items !== board.items) {
      setUndo((prev) => [...prev.slice(-29), board.items]);
      setRedo([]);
    }
    save(next);
  }
  function travel(back: boolean) {
    const next = (back ? undo : redo).at(-1);
    if (!next) return;
    (back ? setUndo : setRedo)((prev) => prev.slice(0, -1));
    (back ? setRedo : setUndo)((prev) => [...prev, board.items]);
    save({ ...board, items: next });
    select('');
  }
  const viewport = useRef<HTMLDivElement>(null);
  const [tool, choose] = useState<'Select' | 'Hand' | 'Frame'>('Select');
  const [selection, select] = useState('');
  const gesture = useRef<Gesture | undefined>(undefined);
  const [draft, stage] = useState<Board>();
  const { items, view } = draft ?? board;
  const selected = items.find((i) => i.id === selection);
  const pages = files.filter((f) => /\.html?$/i.test(f.path));
  function fit(all: Item[]) {
    const el = viewport.current;
    if (!el || !all.length) return initial.view;
    const left = Math.min(...all.map((i) => i.x)),
      top = Math.min(...all.map((i) => i.y));
    const width = Math.max(...all.map((i) => i.x + i.width)) - left,
      height = Math.max(...all.map((i) => i.y + i.height)) - top;
    const zoom = clamp(Math.min((el.clientWidth - 64) / width, (el.clientHeight - 136) / height, 1));
    return { x: (el.clientWidth - width * zoom) / 2 - left * zoom, y: 98 - top * zoom, zoom };
  }
  useEffect(() => {
    const next = board.items.filter((i) => !i.page || pages.some((p) => p.path === i.page));
    const added = pages.filter((f) => !next.some((i) => i.page === f.path));
    if (!added.length && next.length === board.items.length) return;
    const offset = next.length ? Math.max(...next.map((i) => i.y + i.height)) + 180 : 0;
    const cols = Math.min(3, added.length);
    added.forEach((f, i) =>
      next.push({
        id: 'page:' + f.path,
        name: f.path.split('/').pop()!,
        page: f.path,
        x: (i % cols) * 1380,
        y: offset + Math.floor(i / cols) * 1220,
        width: 1280,
        height: 1040,
      }),
    );
    setUndo([]);
    setRedo([]);
    save({ items: next, view: fit(next) });
  }, [board, files]);
  function zoom(factor: number) {
    const el = viewport.current!;
    const z = clamp(view.zoom * factor);
    const x = el.clientWidth / 2,
      y = el.clientHeight / 2;
    save({
      items,
      view: { zoom: z, x: x - ((x - view.x) * z) / view.zoom, y: y - ((y - view.y) * z) / view.zoom },
    });
  }
  function start(e: PointerEvent<HTMLDivElement>) {
    if (e.button !== 0 || gesture.current) return;
    const el = e.target as HTMLElement;
    const id = el.closest<HTMLElement>('[data-item]')?.dataset.item;
    let item = items.find((i) => i.id === id);
    const kind =
      tool === 'Frame'
        ? 'create'
        : tool === 'Hand' || !item
          ? 'pan'
          : el.closest('.ds-resize')
            ? 'resize'
            : 'move';
    if (kind === 'create') {
      const rect = e.currentTarget.getBoundingClientRect();
      item = {
        id: crypto.randomUUID(),
        name: 'Frame ' + (items.filter((i) => !i.page).length + 1),
        x: Math.round((e.clientX - rect.left - view.x) / view.zoom),
        y: Math.round((e.clientY - rect.top - view.y) / view.zoom),
        width: 640,
        height: 420,
      };
      stage({ items: [...items, item], view });
    }
    e.currentTarget.focus({ preventScroll: true });
    select(kind === 'pan' ? '' : item?.id || '');
    gesture.current = { pointer: e.pointerId, x: e.clientX, y: e.clientY, kind, item, original: board };
    e.currentTarget.setPointerCapture(e.pointerId);
  }
  function move(e: PointerEvent) {
    const g = gesture.current;
    if (!g || g.pointer !== e.pointerId) return;
    const {
      item,
      original: { view, items },
    } = g;
    const dx = e.clientX - g.x,
      dy = e.clientY - g.y;
    if (g.kind === 'pan') {
      stage({ items, view: { ...view, x: view.x + dx, y: view.y + dy } });
      return;
    }
    if (!item || Math.hypot(dx, dy) < 4) return;
    const x = Math.round(dx / view.zoom),
      y = Math.round(dy / view.zoom);
    const next =
      g.kind === 'move'
        ? { ...item, x: item.x + x, y: item.y + y }
        : g.kind === 'resize'
          ? { ...item, width: Math.max(120, item.width + x), height: Math.max(80, item.height + y) }
          : {
              ...item,
              x: item.x + Math.min(x, 0),
              y: item.y + Math.min(y, 0),
              width: Math.max(120, Math.abs(x)),
              height: Math.max(80, Math.abs(y)),
            };
    stage({
      items: g.kind === 'create' ? [...items, next] : items.map((i) => (i.id === item.id ? next : i)),
      view,
    });
  }
  function finish(e: PointerEvent) {
    const g = gesture.current;
    if (!g || g.pointer !== e.pointerId) return;
    gesture.current = undefined;
    if (draft) commit(draft);
    stage(undefined);
    if (g.kind === 'create') choose('Select');
    if (g.kind === 'move' && g.item?.page && Math.hypot(e.clientX - g.x, e.clientY - g.y) < 4) open(g.item.page);
  }
  return (
    <div
      className="ds-board"
      onKeyDown={(e) => {
        if (e.target instanceof HTMLInputElement) return;
        if (e.key === 'Escape') {
          choose('Select');
          select('');
          gesture.current = undefined;
          stage(undefined);
        }
        if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'z') {
          e.preventDefault();
          travel(!e.shiftKey);
        }
        if ((e.key === 'Delete' || e.key === 'Backspace') && selected && !selected.page) {
          e.preventDefault();
          commit({ items: items.filter((i) => i !== selected), view });
          select('');
        }
      }}
    >
      <header>
        <div className="ds-tools">
          {(
            [
              ['Select', MousePointer2],
              ['Hand', Hand],
              ['Frame', Frame],
            ] as const
          ).map(([name, Icon]) => (
            <button
              key={name}
              title={name}
              aria-label={name}
              aria-pressed={tool === name}
              onClick={() => choose(name)}
            >
              <Icon />
            </button>
          ))}
          <button
            title="Undo layout"
            aria-label="Undo layout"
            disabled={!undo.length}
            onClick={() => travel(true)}
          >
            <Undo2 />
          </button>
          <button
            title="Redo layout"
            aria-label="Redo layout"
            disabled={!redo.length}
            onClick={() => travel(false)}
          >
            <Redo2 />
          </button>
          {selected && !selected.page && (
            <>
              <input
                aria-label="Frame name"
                maxLength={70}
                value={selected.name}
                onChange={(e) =>
                  commit({ items: items.map((i) => (i === selected ? { ...i, name: e.target.value } : i)), view })
                }
              />
              <button
                title="Remove frame"
                aria-label="Remove frame"
                onClick={() => {
                  commit({ items: items.filter((i) => i !== selected), view });
                  select('');
                }}
              >
                <Trash2 />
              </button>
            </>
          )}
        </div>
        <div className="ds-tools">
          <button aria-label="Zoom out" title="Zoom out" onClick={() => zoom(0.8)}>
            <Minus />
          </button>
          <button aria-label="Fit canvas" title="Fit canvas" onClick={() => save({ items, view: fit(items) })}>
            <Maximize />
            {Math.round(view.zoom * 100)}%
          </button>
          <button aria-label="Zoom in" title="Zoom in" onClick={() => zoom(1.25)}>
            <Plus />
          </button>
        </div>
      </header>
      <div
        className="ds-viewport"
        aria-label="Design board"
        tabIndex={-1}
        ref={viewport}
        data-tool={tool}
        onPointerDown={start}
        onPointerMove={move}
        onPointerUp={finish}
        onPointerCancel={() => {
          gesture.current = undefined;
          stage(undefined);
        }}
        onWheel={(e) => {
          if (e.ctrlKey || e.metaKey) zoom(Math.exp(-e.deltaY * 0.01));
          else save({ items, view: { ...view, x: view.x - e.deltaX, y: view.y - e.deltaY } });
        }}
      >
        {!items.length && <p>Choose Frame and drag to outline a new design.</p>}
        {items.map((i) => {
          const file = pages.find((f) => f.path === i.page);
          return (
            <div
              key={i.id}
              className="ds-artboard"
              data-item={i.id}
              data-current={i === selected}
              style={{
                left: view.x + i.x * view.zoom,
                top: view.y + i.y * view.zoom,
                width: i.width * view.zoom,
                height: i.height * view.zoom,
              }}
            >
              <button
                onFocus={() => select(i.id)}
                title={i.name}
                aria-label={i.name}
                onClick={(e) => {
                  if (e.detail === 0) {
                    if (i.page) open(i.page);
                    else select(i.id);
                  }
                }}
                onKeyDown={(e) => {
                  const key = e.key;
                  if (!['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown'].includes(key)) return;
                  e.preventDefault();
                  const n = e.shiftKey ? 50 : 10;
                  commit({
                    view,
                    items: items.map((a) =>
                      a !== i
                        ? a
                        : {
                            ...i,
                            x: i.x + (key === 'ArrowLeft' ? -n : key === 'ArrowRight' ? n : 0),
                            y: i.y + (key === 'ArrowUp' ? -n : key === 'ArrowDown' ? n : 0),
                          },
                    ),
                  });
                }}
              >
                <span>{i.name || 'Frame'}</span>
                <div style={{ width: i.width, height: i.height, transform: 'scale(' + view.zoom + ')' }}>
                  {file && <Thumbnail file={file} session={session} edits={edits} />}
                </div>
              </button>
              {!file && <span className="ds-resize" title="Resize frame" />}
            </div>
          );
        })}
      </div>
    </div>
  );
}
