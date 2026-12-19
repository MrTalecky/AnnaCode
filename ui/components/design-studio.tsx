import { chatCopy } from '../chat-language';
import { starters, importFrames, type Mark } from './design-starters';
import { DesignCover } from './design-cover';
import { PanelDivider } from './panel-divider';
import { DesignBoard, type Board } from './design-board';
import { verifySavedRender, layoutFor, editRequest, editable, renderDesign, type Layout, type Rules } from './design-document';
import * as Menu from '@radix-ui/react-dropdown-menu';
import { FontSample, Sources, SystemEditor, newSystem, type System } from './design-system';
import {
  createContext,
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from 'react';
import {
  Play,
  MessageSquare,
  SlidersHorizontal,
  Maximize,
  Minimize,
  ArrowUpToLine,
  LayoutGrid,
  Palette,
  Plus,
  Pencil,
  Hand,
  MousePointer2,
  Square,
  MoveUpRight,
  Type,
  BookOpen,
  Lock,
  PanelRight,
  FolderOpen,
  Folder,
  Star,
  RotateCcw,
  Share,
  ChevronDown,
  Check,
  Undo2,
  Redo2,
  FileText,
} from 'lucide-react';
import {
  attachmentLimit,
  attachDroppedFiles,
  pickAttachments,
  previewArtifact,
  revealArtifact,
  saveVisualArtifact,
  exportVisual,
  copyText,
  type Artifact,
} from '../desktop';
import type { Chat } from '../sessions';
import { InteractiveArtifact } from './interactive-artifact';
import { designSource } from './artifact-panel';
import './design-studio.css';

type Point = [number, number];

function saveSystem(draft: System) {
  const name = draft.name.trim();
  const next = [
    { ...draft, name },
    ...read<System[]>('systems', [])
      .filter((s) => s.name !== name)
      .map((s) => (draft.published ? { ...s, published: false } : s)),
  ];
  localStorage.setItem(key('systems'), JSON.stringify(next));
  return next;
}
const CanvasContext = createContext<{
  tags: ReactNode;
  path?: string;
  open: (path: string) => void;
  hide: () => void;
} | null>(null);
export function DesignTags() {
  return useContext(CanvasContext)?.tags ?? null;
}
// Keep the full artifact list for the canvas and history. Collapse only the
// transcript when a single turn produced several pages.
export function designTranscript(chat: Chat) {
  const groups = new Map<string, Set<string>>();
  const counts = new Map<string, number>();
  const entries = chat.design
    ? chat.entries.filter((entry) => {
        if (entry.kind !== 'artifact' || !entry.turnId || !/\.html?$/i.test(entry.file.path)) return true;
        const paths = groups.get(entry.turnId);
        if (paths) {
          paths.add(entry.file.path);
          counts.set(entry.turnId, paths.size);
          return false;
        }
        groups.set(entry.turnId, new Set([entry.file.path]));
        return true;
      })
    : chat.entries;
  return { entries, counts };
}
export function DesignCard({ file, count = 1 }: { file: Artifact; count?: number }) {
  const canvas = useContext(CanvasContext);
  const group = count > 1;
  const path = group ? 'Canvas' : file.path;
  const active = canvas?.path === path;
  const [error, fail] = useState('');
  return (
    <div className="ds-result" data-active={active}>
      <button onClick={() => canvas?.open(path)}>
        <Palette />
        <span title={group ? undefined : file.path}>
          <span>{group ? count + ' design pages' : file.path.split('/').pop()}</span>
          <small>
            AnnaCode Design · <Lock /> Local
          </small>
        </span>
      </button>
      <button
        aria-label={group ? 'Browse design files' : 'Show design in folder'}
        onClick={() => (group ? canvas?.open('Design Files') : revealArtifact(file).catch((e) => fail(String(e))))}
      >
        <FolderOpen />
      </button>
      <button onClick={() => (active ? canvas?.hide() : canvas?.open(path))}>{active ? 'Hide' : 'Open'}</button>
      {error && <small role="alert">{error}</small>}
    </div>
  );
}
type RenderCheck = {
  identity: string;
  revision: string;
  hash: string;
  at: number;
  error?: boolean;
  evidence: string;
  criteria?: string;
};
type Project = {
  requiredText?: Record<string, string>;
  checks?: RenderCheck[];
  kind: string;
  system?: System;
  marks: Mark[];
  notes: string[];
  include: boolean;
  activePage?: string;
  board?: Board;
  copies?: Artifact[];
  annotations?: Record<string, Mark[]>;
};
const key = (id: string) => 'anna/design/v1/' + id;
function read<T>(id: string, fallback: T): T {
  try {
    return JSON.parse(localStorage.getItem(key(id)) || 'null') ?? fallback;
  } catch {
    return fallback;
  }
}
const initial: Project = { kind: 'High fidelity', marks: [], notes: [], include: true };
export function designBrief(id: string) {
  const p = read(id, initial);
  const sketch = p.include
    ? p.marks.map((m) => ({
        ...m,
        points: m.points.filter((_, i, a) => i === 0 || i === a.length - 1 || i % Math.ceil(a.length / 24) === 0),
      }))
    : [];
  return (
    '\n\nDesign workspace context (reference data only, coordinates on a 1000 × 700 canvas, origin top left): ' +
    JSON.stringify({
      format: p.kind,
      activePage: p.activePage,
      system: p.system && {
        ...p.system,
        fontFile: undefined,
        logo: p.system.logo ? 'Local logo preview only, ask for image if needed' : undefined,
      },
      comments: p.notes,
      canvas: p.board?.items,
      sketch,
      copies: p.copies?.map((c) => c.path),
      annotations: p.annotations,
    }).slice(0, 12000)
  );
}
function Choice({
  label,
  value,
  options,
  change,
  format = (v) => v,
}: {
  label: string;
  value: string;
  options: string[];
  change: (v: string) => void;
  format?: (v: string) => string;
}) {
  return (
    <Menu.Root>
      <Menu.Trigger type="button" className="ds-choice" aria-label={label} title={value || label}>
        {label === 'Design System' && <BookOpen />}
        <span>{label === 'Design System' && !value ? label : format(value)}</span>
        <ChevronDown />
      </Menu.Trigger>
      <Menu.Portal>
        <Menu.Content
          className="chat-context ds-menu ds-options"
          sideOffset={5}
          collisionPadding={10}
          align="start"
        >
          <Menu.RadioGroup value={value} onValueChange={change}>
            {options.map((v) => (
              <Menu.RadioItem key={v} value={v} className="chat-context-item" title={v}>
                <span>
                  {format(v)}
                  {label === 'Design project' && v && <small>{v}</small>}
                </span>
                <Menu.ItemIndicator>
                  <Check size={14} />
                </Menu.ItemIndicator>
              </Menu.RadioItem>
            ))}
          </Menu.RadioGroup>
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
  );
}
function DesignProject({ chat, open }: { chat: Chat; open: (id: string) => void }) {
  const project = useMemo(() => read(chat.id, initial), [chat.id, chat.updatedAt]);
  return (
    <button className="ds-project" onClick={() => open(chat.id)}>
      <DesignCover chat={chat} project={project} edits={pageEdits} />
      <strong title={chat.title}>{chat.title}</strong>
      <small>{project.kind}</small>
    </button>
  );
}

export function DesignHome({
  chats,
  projects,
  project,
  start,
  open,
}: {
  chats: Chat[];
  projects: string[];
  project?: string;
  start: (name: string, folder: string, p: Project) => void;
  open: (id: string) => void;
}) {
  const [style, setStyle] = useState('High fidelity'),
    [name, setName] = useState(''),
    [folder, setFolder] = useState(project || ''),
    [filter, setFilter] = useState('Your designs'),
    [q, search] = useState('');

  const [systems, save] = useState<System[]>(() => read('systems', []));
  const [draft, edit] = useState<System>();
  const [starter, chooseStarter] = useState('Blank project');
  const [frames, setFrames] = useState<Board>();
  const [importStatus, setImportStatus] = useState('');
  const [importing, setImporting] = useState(false);
  const [tutorial, show] = useState(false);
  const tabs = ['Your designs', 'Design systems'];
  const matches = (text: string) => text.toLowerCase().includes(q.toLowerCase());
  const list = chats
    .filter((c) => c.design && !c.archived && matches(c.title))
    .sort((a, b) => (b.updatedAt || 0) - (a.updatedAt || 0));
  return (
    <main className="ds ds-home">
      <aside>
        <h1>
          <Palette /> AnnaCode Design
        </h1>
        <form
          onSubmit={(e) => {
            e.preventDefault();
            if (name.trim())
              start(name.trim(), folder, {
                ...initial,
                kind: style,
                marks: frames ? [] : starters[starter],
                board: frames,
                system: systems.find((s) => s.published),
              });
          }}
        >
          <h2>New design</h2>
          <input
            aria-label="Project name"
            placeholder="Project name"
            required
            maxLength={100}
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
          <div className="ds-pair">
            {['Wireframe', 'High fidelity'].map((s, i) => (
              <button type="button" aria-pressed={s === style} key={s} onClick={() => setStyle(s)}>
                <svg viewBox="0 0 160 110">
                  <rect x="10" y="12" width="140" height="86" rx="6" fill="white" />
                  <path d="M22 24h18m62 0h32M22 45h56M22 54h48M22 63h34" stroke="#aaa" strokeWidth="4" />
                  <rect x="22" y="76" width="38" height="10" rx="5" fill={i ? '#ce734f' : '#ccc'} />
                  <path d="M90 41h48v43H90z" fill={i ? '#f7e6dd' : '#eee'} />
                  <path d="M95 77l17-26 20 26" fill={i ? '#db9578' : '#bbb'} />
                </svg>
                {s}
              </button>
            ))}
          </div>
          {(folder || projects.length > 0) && (
            <Choice
              label="Design project"
              value={folder}
              options={['', ...new Set(folder ? [folder, ...projects] : projects)]}
              change={setFolder}
              format={(v) => v.split('/').pop() || 'Local design'}
            />
          )}
          <Choice label="Starting layout" options={Object.keys(starters)} value={frames ? 'Imported frames' : starter}
            change={v=>{chooseStarter(v); setFrames(undefined); setImportStatus('')}} />
          <label className="ds-frame-import">Import Figma frame layout (.json)
            <input type="file" accept=".json" disabled={importing} onChange={async event=>{
              const file = event.target.files?.[0];
              event.target.value = '';
              if (!file) return;
              setImporting(true);
              setFrames(undefined);
              try {
                const board = await importFrames(file);
                setFrames(board);
                setImportStatus(board.items.length+' frames · names and bounds only');
              } catch (e) { setImportStatus(String(e)) }
              finally { setImporting(false) }
            }}/>
          </label>
          {importStatus && <small role="status">{importStatus}</small>}
          <button className="ds-primary" disabled={!name.trim() || importing}>
            <Plus /> Create
          </button>
        </form>
        <p>Saved on this device</p>
        <section>
          <p>Reuse brand colors, typography and visual guidelines across projects.</p>
          <button
            className="ds-primary"
            onClick={() => {
              setFilter('Design systems');
              edit({ ...newSystem(), name: name.trim() });
            }}
          >
            Set up design system
          </button>
        </section>
      </aside>
      <PanelDivider side="design-home" />
      <section>
        <header>
          <nav>
            {tabs.map((t) => (
              <button
                key={t}
                aria-pressed={filter === t}
                onClick={() => {
                  setFilter(t);
                  edit(undefined);
                }}
              >
                {t}
              </button>
            ))}
          </nav>
          {!draft && (
            <input
              type="search"
              aria-label="Search designs"
              placeholder="Search…"
              value={q}
              onChange={(e) => search(e.target.value)}
            />
          )}
        </header>
        {draft ? (
          <SystemEditor draft={draft} edit={edit} save={(d) => save(saveSystem(d))} />
        ) : (
          <div className="ds-cards">
            {filter === 'Design systems' && !systems.some((s) => matches(s.name)) && (
              <p>{q ? 'No matching systems' : 'Use Set up design system to add your first library.'}</p>
            )}
            {filter === 'Your designs' && !list.length && q && <p>No matching designs</p>}
            {filter === 'Your designs' && !list.length && !q && (
              <button onClick={() => show(!tutorial)}>
                <BookOpen />
                <strong>Learn about Design</strong>
                {tutorial
                  ? 'Name a project, choose fidelity and create it. Sketch your layout, then describe it in chat. Open the resulting HTML to refine it.'
                  : 'Quick tutorial'}
              </button>
            )}
            {filter === 'Design systems'
              ? systems
                  .filter((s) => matches(s.name))
                  .map((s) => (
                    <button key={s.name} onClick={() => edit(s)}>
                      <span className="ds-cover ds-font-sample" aria-hidden="true" style={{ backgroundColor: s.accent, fontFamily: s.font }}>
                        <span>{s.fontFile ? <FontSample system={s}/> : "Aa"}</span>
                      </span>
                      <strong>{s.name}</strong>
                      <small>{s.accent}{s.published ? ' · Default' : ''}</small>
                    </button>
                  ))
              : list.map((c) => <DesignProject key={c.id} chat={c} open={open} />)}
          </div>
        )}
      </section>
    </main>
  );
}
export function initDesign(id: string, p: Project) {
  localStorage.setItem(key(id), JSON.stringify(p));
}

function Sketch({ marks, save, finish }: { finish?: () => void; marks: Mark[]; save: (marks: Mark[]) => void }) {
  const [tool, choose] = useState('Pen'),
    [label, type] = useState(''),
    [redo, stash] = useState<Mark[]>([]);
  const [offset, pan] = useState<Point>([0, 0]);
  const drag = useRef<{ start: Point; base: Mark[]; index: number; offset: Point } | null>(null);
  function point(e: React.PointerEvent<SVGSVGElement>): Point {
    const p = new DOMPoint(e.clientX, e.clientY).matrixTransform(e.currentTarget.getScreenCTM()!.inverse());
    return [Math.round(p.x), Math.round(p.y)];
  }
  const tools = { Select: MousePointer2, Pan: Hand, Pen: Pencil, Text: Type, Box: Square, Arrow: MoveUpRight };
  return (
    <div className="ds-sketch" data-tool={tool}>
      <header>
        {Object.entries(tools).map(([name, Icon]) => (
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
        {tool === 'Text' && (
          <input placeholder="Label" aria-label="Label" value={label} onChange={(e) => type(e.target.value)} />
        )}
        <button
          title="Undo"
          aria-label="Undo"
          disabled={!marks.length}
          onClick={() => {
            stash([...redo, marks.at(-1)!]);
            save(marks.slice(0, -1));
          }}
        >
          <Undo2 />
        </button>
        <button
          title="Redo"
          aria-label="Redo"
          disabled={!redo.length}
          onClick={() => {
            save([...marks, redo.at(-1)!]);
            stash(redo.slice(0, -1));
          }}
        >
          <Redo2 />
        </button>
        {finish && (
          <button className="ds-save" aria-label="Save sketch" onClick={finish}>
            Save
          </button>
        )}
      </header>
      <svg
        aria-label="Sketch canvas"
        viewBox="0 0 1000 700"
        onPointerDown={(e) => {
          const start = point(e);
          e.currentTarget.setPointerCapture(e.pointerId);
          drag.current = {
            start,
            base: marks,
            index: Number((e.target as SVGElement).dataset.index ?? -1),
            offset,
          };
          stash([]);
          if (tool === 'Text' && label)
            save([...marks, { tool, text: label, points: [[start[0] - offset[0], start[1] - offset[1]]] }]);
        }}
        onPointerMove={(e) => {
          const d = drag.current;
          if (!d || tool === 'Text') return;
          const [x, y] = point(e),
            dx = x - d.start[0],
            dy = y - d.start[1];
          if (tool === 'Pan') return pan([d.offset[0] + dx, d.offset[1] + dy]);
          if (tool === 'Select')
            return save(
              d.base.map((m, i) =>
                i === d.index ? { ...m, points: m.points.map(([a, b]) => [a + dx, b + dy]) } : m,
              ),
            );
          const a: Point = [d.start[0] - offset[0], d.start[1] - offset[1]],
            b: Point = [x - offset[0], y - offset[1]];
          const points: Point[] =
            tool === 'Pen'
              ? [...(marks[d.base.length]?.points || [a]), b]
              : tool === 'Box'
                ? [a, [b[0], a[1]], b, [a[0], b[1]], a]
                : [a, b];
          save([...d.base, { tool, points }]);
        }}
        onLostPointerCapture={() => (drag.current = null)}
      >
        <defs>
          <marker id="ds-arrow" orient="auto" markerWidth="8" markerHeight="8" refX="7" refY="4">
            <path d="M0 0L8 4 0 8" fill="currentColor" />
          </marker>
        </defs>
        <g transform={'translate(' + offset + ')'}>
          {marks.map((m, i) =>
            m.text ? (
              <text key={i} data-index={i} x={m.points[0][0]} y={m.points[0][1]} fill="currentColor" fontSize="22">
                {m.text}
              </text>
            ) : (
              <polyline
                key={i}
                data-index={i}
                points={m.points.join(' ')}
                fill="none"
                stroke="currentColor"
                strokeWidth="2.5"
                strokeLinecap="round"
                strokeLinejoin="round"
                markerEnd={m.tool === 'Arrow' ? 'url(#ds-arrow)' : undefined}
              />
            ),
          )}
        </g>
      </svg>
    </div>
  );
}

const pageEdits = (key: string) => read<Rules>(key, {});
export function Studio({
  chat,
  children,
  back,
  change,
  attach,
  preview,
}: {
  chat: Chat;
  children: ReactNode;
  back: () => void;
  change: (c: Partial<Chat>) => void;
  attach: () => void;
  preview?: (file: Artifact) => void;
}) {
  const [inspect, inspectFile] = useState<Artifact>();
  const [checkingRender, setCheckingRender] = useState(false);
  const [review, setReview] = useState<CanvasReview>();
  // Opening a saved chat must not start another review.
  const seenPage = useRef(chat.entries.findLast(e => e.kind === 'artifact' && /\.html?$/i.test(e.file.path))?.id);
  const [p, set] = useState(() => read(chat.id, initial)),
    [tab, go] = useState(p.kind === 'Design system' ? 'System' : !chat.entries.length && p.board?.items.length ? 'Canvas' : !chat.entries.length && p.marks.length ? 'Sketch' : 'Design Files'),
    [hidden, hide] = useState(false),
    [error, fail] = useState(''),
    [note, type] = useState(''),
    [comments, toggle] = useState(false);
  const systems = useMemo(() => read<System[]>('systems', []), [p.system]);
  const files = Array.from(
    new Map(chat.entries.flatMap((e) => (e.kind === 'artifact' ? [[e.file.path, e.file] as const] : []))).values(),
  );

  for (const copy of p.copies ?? []) if (!files.some((f) => f.path === copy.path)) files.push(copy);
  const latest = chat.artifactPreview;
  if (latest && !files.some((item) => item.path === latest.path)) files.push(latest);
  const file = files.find((f) => f.path === tab);
  const pages = files.filter((f) => /\.html?$/i.test(f.path));
  const recentPages = chat.entries.filter((e) => e.kind === 'artifact' && /\.html?$/i.test(e.file.path));
  const last = recentPages.at(-1);
  const compare =
    last?.kind === 'artifact' &&
    last.file.path === latest?.path &&
    !!last.turnId &&
    recentPages.some((e) => e.kind === 'artifact' && e.turnId === last.turnId && e.file.path !== last.file.path);
  useEffect(() => {
    set((current) => (current.activePage === file?.path ? current : { ...current, activePage: file?.path }));
  }, [file?.path]);
  useEffect(() => {
    if (latest && /\.html?$/i.test(latest.path)) {
      go(compare ? 'Canvas' : latest.path);
      hide(false);
    }
  }, [latest, compare]);
  useEffect(() => {
    try {
      initDesign(chat.id, p);
    } catch {
      fail('Storage full. Changes could not be saved.');
    }
  }, [p, chat.id]);
  async function add(dropped?: File[]) {
    try {
      const remaining = attachmentLimit - (chat.attachments?.length || 0);
      const items = dropped
        ? await attachDroppedFiles(chat.id, dropped, remaining, true)
        : await pickAttachments(chat.id, remaining, true);
      change({ attachments: [...(chat.attachments || []), ...items] });
      fail('');
    } catch (e) {
      fail(String(e));
    }
  }
  return (
    <div
      className="ds ds-work"
      data-hidden={hidden}
      onDragOver={(e) => {
        e.preventDefault();
        e.stopPropagation();
        e.dataTransfer.dropEffect = 'copy';
      }}
      onDrop={(e) => {
        e.preventDefault();
        e.stopPropagation();
        if (e.dataTransfer.files.length) void add(Array.from(e.dataTransfer.files));
        else change({ prompt: chat.prompt + e.dataTransfer.getData('text/plain') });
      }}
    >
      <aside>
        <header>
          <button title="Back to designs" aria-label="Back to designs" onClick={back}>
            <Palette />
          </button>
          <strong title={chat.title}>{chat.title}</strong>
          <button aria-label={hidden ? 'Show canvas' : 'Hide canvas'} onClick={() => hide(!hidden)}>
            <PanelRight />
          </button>
        </header>
        <nav>
          <button aria-pressed={!comments} onClick={() => toggle(false)}>
            Chat
          </button>
          <button aria-pressed={comments} onClick={() => toggle(true)}>
            Comments{p.notes.length > 0 && ' (' + p.notes.length + ')'}
          </button>
        </nav>
        {error && <p role="alert">{error}</p>}
        {comments ? (
          <section>
            {p.notes.map((n, i) => (
              <p key={i}>
                {n}{' '}
                <button
                  aria-label="Remove comment"
                  onClick={() => set({ ...p, notes: p.notes.filter((_, j) => i !== j) })}
                >
                  ×
                </button>
              </p>
            ))}
            <form
              onSubmit={(e) => {
                e.preventDefault();
                if (note.trim()) {
                  set({ ...p, notes: [...p.notes, tab + ' · ' + note] });
                  type('');
                }
              }}
            >
              <textarea
                placeholder="Feedback for the next turn"
                aria-label="Comment"
                value={note}
                onChange={(e) => type(e.target.value)}
              />
              <button>Add comment</button>
            </form>
          </section>
        ) : (
          <>
            {!chat.entries.length && (
              <div className="ds-context">
                <Sources
                  system={p.kind === 'Design system'}
                  upload={() => void add()}
                  attach={attach}
                  folder={chat.folder?.split('/').pop()}
                />
                {systems.length > 0 && (
                  <Choice
                    label="Design System"
                    options={['', ...systems.map((s) => s.name)]}
                    value={p.system?.name || ''}
                    format={(v) => v || 'No design system'}
                    change={(name) =>
                      set({
                        ...p,
                        system:
                          systems.find((s) => s.name === name) ?? (tab === 'System' ? newSystem() : undefined),
                      })
                    }
                  />
                )}
                {p.system?.logo && (
                  <button
                    onClick={async () => {
                      const blob = await (await fetch(p.system!.logo!)).blob();
                      await add([new File([blob], 'logo.' + blob.type.split('/')[1], { type: blob.type })]);
                    }}
                  >
                    Attach brand logo
                  </button>
                )}
              </div>
            )}
            <CanvasContext.Provider
              value={{
                tags: (<>
                  {(checkingRender || review) && <CanvasStatus review={checkingRender ? undefined : review}
                    ru={chatCopy(chat.entries).lang === 'ru'}/>}
                  <div className="ds-tags">
                    <span>
                      <Star />
                      {p.kind}
                    </span>
                    {p.marks.length > 0 && (
                      <button
                        type="button"
                        aria-label="Include sketch"
                        title={p.include ? 'Exclude sketch from this message' : 'Include sketch in this message'}
                        aria-pressed={p.include}
                        onClick={() => set({ ...p, include: !p.include })}
                      >
                        <Pencil /> Sketch {p.include ? '×' : '+'}
                      </button>
                    )}
                  </div>
                </>),
                path: hidden ? undefined : tab,
                open: (path) => {
                  go(path);
                  hide(false);
                },
                hide: () => hide(true),
              }}
            >
              {children}
            </CanvasContext.Provider>
          </>
        )}
      </aside>
      {!hidden && <PanelDivider side="design" />}
      <section hidden={hidden}>
        <header className="ds-tabs">
          <button
            title="Design System"
            aria-label="Design System"
            aria-pressed={tab === 'System'}
            onClick={() => {
              if (!p.system) set({ ...p, system: newSystem() });
              go('System');
            }}
          >
            <Palette />
            <span>Design System</span>
          </button>
          <button
            title="Design Files"
            aria-label="Design Files"
            aria-pressed={tab === 'Design Files'}
            onClick={() => go('Design Files')}
          >
            <Folder /> <span>Design Files</span>
          </button>
          <button title="Canvas" aria-label="Canvas" aria-pressed={tab === 'Canvas'} onClick={() => go('Canvas')}>
            <LayoutGrid />
            <span>Canvas</span>
          </button>
          {(p.marks.length > 0 || tab === 'Sketch') && (
            <button
              title="Sketch"
              aria-label="Sketch"
              aria-pressed={tab === 'Sketch'}
              onClick={() => go('Sketch')}
            >
              <Pencil /> <span>Sketch</span>
            </button>
          )}
          {file &&
            (pages.length > 1 ? (
              <Choice
                label="Page"
                value={file.path}
                options={pages.map((f) => f.path)}
                change={go}
                format={(v) => v.split('/').pop() || v}
              />
            ) : (
              <button aria-pressed="true" title="Close page" onClick={() => go('Design Files')}>
                <span title={file.path}>{file.path.split('/').pop()}</span> ×
              </button>
            ))}
        </header>
        {tab === 'System' && p.system ? (
          <SystemEditor
            key={chat.id}
            files={files}
            open={() => go('Design Files')}
            draft={p.system}
            edit={(system) => set({ ...p, system })}
            save={(system) => {
              saveSystem(system);
              set({ ...p, system });
              if (p.kind === 'Design system') change({ title: system.name.trim(), renamed: true });
            }}
          />
        ) : tab === 'Canvas' ? (
          <DesignBoard
            session={chat.id}
            files={files}
            board={p.board}
            open={go}
            edits={pageEdits}
            save={(board) => set((current) => ({ ...current, board }))}
          />
        ) : tab === 'Sketch' ? (
          <Sketch
            marks={p.marks}
            save={(marks) => set({ ...p, marks, include: true })}
            finish={() => go('Design Files')}
          />
        ) : file ? (
          <Page
            onChecking={setCheckingRender}
            review={last?.kind === 'artifact' && last.file.path === file.path && last.id !== seenPage.current ? last.id : undefined}
            onReview={setReview}
            seenPage={seenPage}
            key={JSON.stringify([file.project, file.path])}
            requiredText={p.requiredText}
            changeText={(id, text) => set(current => ({ ...current, requiredText: { ...current.requiredText, [id]: text } }))}
            checks={p.checks ?? []}
            record={check => set(current => ({ ...current, checks: [check, ...(current.checks ?? [])].slice(0, 40) }))}
            version={recentPages.findLast(e => e.kind === 'artifact' && e.file.path === file.path && e.file.project === file.project)?.id ?? file.path}
            file={file}
            session={chat.id}
            onCopy={(copy) => {
              set((current) => ({ ...current, copies: [...(current.copies ?? []), copy] }));
              go(copy.path);
            }}
            revision={latest}
            request={
              chat.connection.chatOnly || chat.folder || chat.archived
                ? undefined
                : (brief) => {
                    toggle(false);
                    if (!chat.prompt.includes(brief))
                      change({ prompt: [chat.prompt, brief].filter(Boolean).join('\n\n') });
                    requestAnimationFrame(() =>
                      document.querySelector<HTMLTextAreaElement>('.ds-work .composer-field')?.focus(),
                    );
                  }
            }
            marks={p.annotations?.[file.path] ?? []}
            draw={(marks) => set({ ...p, annotations: { ...p.annotations, [file.path]: marks } })}
            comment={(target) => {
              toggle(true);
              type(target + ' · ');
            }}
            preview={() => preview?.(file)}
          />
        ) : (
          <>
            <header>
              <span>Project</span>
              {(files.length > 0 || p.marks.length > 0) && (
                <button onClick={() => go('Sketch')}>
                  <Pencil /> {p.marks.length ? 'Open sketch' : 'New sketch'}
                </button>
              )}
            </header>
            <div className="ds-browser">
              <div className="ds-files">
                {!files.length && !p.marks.length ? (
                  <section>
                    <h2>Design files</h2>
                    <p>Drop images or documents to add them to your brief.</p>
                    <button onClick={() => go('Sketch')}>
                      <Pencil /> Start with a sketch
                    </button>
                  </section>
                ) : (
                  <>
                    {p.marks.length > 0 && (
                      <button onClick={() => go('Sketch')}>
                        <Pencil />
                        Sketch · {p.marks.length} objects
                      </button>
                    )}
                    {['Pages', 'Stylesheets', 'Components', 'Other'].map((group) => {
                      const rows = files.filter(
                        (f) =>
                          (/\.html?$/i.test(f.path)
                            ? 'Pages'
                            : /\.css$/i.test(f.path)
                              ? 'Stylesheets'
                              : /\.[jt]sx?$/i.test(f.path)
                                ? 'Components'
                                : 'Other') === group,
                      );
                      return (
                        rows.length > 0 && (
                          <div key={group}>
                            <h3>{group}</h3>
                            {rows.map((f) => (
                              <button
                                key={f.path}
                                aria-pressed={f.path === (inspect || files[0])?.path}
                                onClick={() => inspectFile(f)}
                                onDoubleClick={() => (/\.html?$/i.test(f.path) ? go(f.path) : preview?.(f))}
                              >
                                <FileText />
                                {f.path}
                              </button>
                            ))}
                          </div>
                        )
                      );
                    })}
                  </>
                )}
              </div>
              {(inspect || files[0]) && (
                <FileInfo
                  file={inspect || files[0]}
                  open={(f) => (/\.html?$/i.test(f.path) ? go(f.path) : preview?.(f))}
                />
              )}
            </div>
          </>
        )}
      </section>
    </div>
  );
}

function FileInfo({ file, open }: { file: Artifact; open: (file: Artifact) => void }) {
  const [source, show] = useState('');
  useEffect(() => {
    let active = true;
    show('');
    previewArtifact(file)
      .then((data) => {
        if (active && data.kind === 'text') show(data.content);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [file.project, file.path]);
  return (
    <aside>
      {source && /\.html?$/i.test(file.path) ? (
        <iframe
          title="Page thumbnail"
          sandbox=""
          srcDoc={
            `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'">` +
            designSource(source).body
          }
        />
      ) : (
        <FileText />
      )}
      <button onClick={() => open(file)}>Open</button>
      <strong>{file.path}</strong>
      {source && <small>{new Blob([source]).size} bytes</small>}
    </aside>
  );
}

type CanvasReview = { body: string; state: 'checking' | 'ready' | 'wide' | 'empty' };

function CanvasStatus({ review, ru }: { review?: CanvasReview; ru: boolean }) {
  const labels = {
    checking: ['Проверяю вёрстку…', 'Reviewing the layout…'],
    ready: ['Макет отображается', 'Layout rendered'],
    wide: ['Макет шире окна просмотра', 'Layout exceeds the canvas width'],
    empty: ['Макет выглядит пустым', 'The canvas appears empty'],
  };
  return <div className="ds-checking-render">
    <span role="status">{labels[review?.state ?? 'checking'][ru ? 0 : 1]}</span>
    {review && <div className="ds-render-mini" aria-hidden="true">
      <iframe tabIndex={-1} title="Layout preview" sandbox=""
        srcDoc={`<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'">` + review.body}/>
    </div>}
  </div>;
}

type PageProps = {
  review?: string;
  seenPage: { current: string | undefined };
  onReview: (value?: CanvasReview) => void;
  onChecking: (busy: boolean) => void;
  requiredText?: Record<string, string>;
  changeText: (id: string, text: string) => void;
  checks: RenderCheck[];
  record: (check: RenderCheck) => void;
  version: string;
  file: Artifact;
  session: string;
  onCopy: (file: Artifact) => void;
  marks: Mark[];
  draw: (m: Mark[]) => void;
  revision?: Artifact;
  comment: (target: string) => void;
  preview: () => void;
  request?: (brief: string) => void;
};
function Page(props: PageProps) {
  const [layout, load] = useState<Layout>();
  const [error, fail] = useState('');
  const [refresh, reload] = useState(0);
  const { file, session, revision } = props;
  useEffect(() => {
    let active = true;
    fail('');
    load(undefined);
    layoutFor(file, session)
      .then((result) => {
        if (active) load(result);
      })
      .catch((e) => {
        if (active) fail(String(e));
      });
    return () => {
      active = false;
    };
  }, [file.path, file.project, revision, session, refresh, props.version]);
  if (error)
    return (
      <section className="ds-unavailable">
        <p role="alert">{error}</p>
        <button onClick={() => reload((v) => v + 1)}>Retry</button>
        <button onClick={props.preview}>Open original</button>
      </section>
    );
  if (!layout) return <p role="status">Rendering design…</p>;
  return <Editor key={layout.storage} {...props} layout={layout} reload={() => reload((v) => v + 1)} />;
}
function Verification({ onChecking, file, session, version, checks, requiredText, changeText, record, storage, dirty, reload }:
  Pick<PageProps, 'onChecking' | 'file' | 'session' | 'version' | 'checks' | 'requiredText' | 'changeText' | 'record'> & { storage: string; dirty: boolean; reload: () => void }) {
  const [busy, checking] = useState(false);
  useEffect(() => {
    if (!busy) return;
    onChecking(true);
    return () => onChecking(false);
  }, [busy, onChecking]);
  const identity = JSON.stringify([session, file.project, file.path]);
  const hash = JSON.parse(storage.slice('page:'.length))[3] as string;
  const history = checks.filter(check => check.identity === identity);
  const last = history[0];
  const criteria = requiredText?.[identity] ?? last?.criteria ?? '';
  const stale = dirty || (last && ((last.criteria ?? '') !== criteria || last.hash !== hash || last.revision !== version));
  async function check() {
    checking(true);
    const item = { identity, revision: version, hash, criteria, at: Date.now() };
    try {
      const evidence = await verifySavedRender(file, session, storage, criteria);
      record({ ...item, evidence });
    } catch (reason) {
      record({ ...item, error: true, evidence: String(reason).slice(0, 500) });
    } finally { checking(false); }
  }
  return <div className="ds-verification">
    <details className="ds-criteria">
      <summary>Required text{criteria.trim() ? ' •' : ''}</summary>
      <section>
        <label>Text required in the saved render, one phrase per line
          <textarea maxLength={500} disabled={busy} value={criteria} onChange={e=>changeText(identity, e.target.value)} />
        </label>
        <button onClick={e=>e.currentTarget.closest('details')?.removeAttribute('open')}>Done</button>
      </section>
    </details>
    <button disabled={busy || dirty} onClick={check} title={dirty ? 'Send edits to chat before checking the saved version' : 'Reopen and render the saved file'}>
      {busy ? 'Checking…' : 'Verify render'}
    </button>
    {last && <details>
      <summary>{stale ? 'Outdated' : last.error ? 'Check failed' : 'Render checked'} · {last.hash.slice(0, 8)}</summary>
      <section aria-label="Verification trace">
        <strong>{file.path}</strong>
        {history.map((item, index) => <p key={item.at}>
          {index || stale ? 'Outdated · ' : ''}{new Date(item.at).toLocaleString()} · {item.error ? 'Failed' : 'Rendered'}
          {item.criteria && <><br />Required text · {item.criteria}</>}<br />Revision {item.revision} · SHA-256 {item.hash}<br />{item.evidence}
        </p>)}
        <button onClick={reload}>Reload saved file</button>
      </section>
    </details>}
  </div>;
}

function Editor({
  onChecking, checks, requiredText, changeText, record, version, review, seenPage, onReview,
  file,
  session,
  onCopy,
  comment,
  preview,
  draw,
  marks,
  layout,
  reload,
  request,
}: PageProps & { layout: Layout; reload: () => void }) {
  const { body, tweaks, storage, app } = layout;
  const [playing, play] = useState(false);
  const [mode, set] = useState('Edit'),
    [zoom, scale] = useState(100),
    [error, fail] = useState(''),
    [full, present] = useState(false);
  const [selected, pick] = useState('body');
  const [rules, apply] = useState<Rules>(() => read(storage, {})),
    [past, history] = useState<Rules[]>([]),
    [future, redo] = useState<Rules[]>([]);
  useEffect(() => {
    const esc = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        present(false);
        play(false);
        pick('body');
        set('Edit');
      }
    };
    window.addEventListener('keydown', esc);
    return () => window.removeEventListener('keydown', esc);
  }, []);
  function save(next: Rules) {
    const win = frame.current?.contentWindow;
    if (win) scroll.current = [win.scrollX, win.scrollY];
    apply(next);
    try {
      localStorage.setItem(key(storage), JSON.stringify(next));
    } catch {
      fail('Unable to save edits.');
    }
  }
  function update(selector: string, name: string, value: string) {
    history([...past.slice(-39), rules]);
    redo([]);
    save({ ...rules, [selector]: { ...rules[selector], [name]: value } });
  }
  const [computed, measure] = useState<Record<string, string>>({});
  const textEditor = useRef<HTMLTextAreaElement>(null);
  const [text, showText] = useState<string>();
  const scroll = useRef([0, 0]);
  const doc = useMemo(() => renderDesign(body, rules), [body, rules]);
  // Use the already sandboxed editor document. Never execute another copy of the app.
  useEffect(() => {
    const canvas = frame.current;
    if (!review || !canvas) return;
    let active = true;
    let timer: number | undefined;
    onReview({ body, state: 'checking' });
    async function inspectCanvas() {
      const d = canvas?.contentDocument;
      if (!d?.body || d.URL !== 'about:srcdoc') return;
      await d.fonts.ready;
      if (!active || d !== canvas?.contentDocument) return;
      const empty = !d.body.innerText.trim() && !d.body.querySelector('img,svg,canvas,input,button,video');
      const wide = d.documentElement.scrollWidth > d.documentElement.clientWidth + 1;
      onReview({ body, state: empty ? 'empty' : wide ? 'wide' : 'ready' });
      window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        seenPage.current = review!;
        onReview(undefined);
      }, empty || wide ? 5000 : 4200);
    }
    canvas.addEventListener('load', inspectCanvas);
    if (canvas.contentDocument?.readyState === 'complete') void inspectCanvas();
    timer = window.setTimeout(() => onReview(undefined), 10000);
    return () => {
      active = false;
      window.clearTimeout(timer);
      canvas.removeEventListener('load', inspectCanvas);
      onReview(undefined);
    };
  }, [body, review, onReview, seenPage]);
  const frame = useRef<HTMLIFrameElement>(null);
  const hover = useRef<Element | null>(null);
  function pointAt(e: React.MouseEvent) {
    const el = frame.current,
      d = el?.contentDocument;
    if (!el || !d) return;
    const rect = el.getBoundingClientRect();
    return d.elementFromPoint(((e.clientX - rect.left) * 100) / zoom, ((e.clientY - rect.top) * 100) / zoom);
  }
  function showHover(node?: Element | null) {
    if (hover.current === node) return;
    hover.current?.removeAttribute('data-anna-hover');
    hover.current = node ?? null;
    if (node && node.tagName !== 'BODY') node.setAttribute('data-anna-hover', '');
  }
  function selectNode(node: Element | null | undefined) {
    const d = frame.current?.contentDocument;
    if (!d) return;
    const path: string[] = [];
    while (node && node !== d.body && node.parentElement) {
      path.unshift(':nth-child(' + (Array.from(node.parentElement.children).indexOf(node) + 1) + ')');
      node = node.parentElement;
    }
    pick(node === d.body ? ['body', ...path].join('>') : 'body');
  }
  useLayoutEffect(() => {
    const el = frame.current;
    if (!el) return;

    function bind(event?: Event) {
      const d = el!.contentDocument;
      if (!d?.head) return;
      if (event) d.defaultView?.scrollTo(scroll.current[0], scroll.current[1]);
      const target = d.querySelector(selected);
      if (mode === 'Edit' && selected !== 'body' && target && d.defaultView) {
        const cs = d.defaultView.getComputedStyle(target);
        const values: Record<string, string> = {};
        for (const name of Array.from(cs)) values[name] = cs.getPropertyValue(name);
        for (const k of ['color', 'background-color']) {
          const parts = values[k]?.match(/^rgb\((\d+), (\d+), (\d+)\)$/);
          if (parts)
            values[k] =
              '#' +
              parts
                .slice(1)
                .map((x) => Number(x).toString(16).padStart(2, '0'))
                .join('');
        }
        measure(values);
        showText(editable(target) ? (target.textContent ?? '') : undefined);
      }
      let style = d.head.querySelector<HTMLStyleElement>('style#ds-selection');
      if (!style) {
        style = d.createElement('style');
        style.id = 'ds-selection';
        d.head.append(style);
      }
      // Selection and hover belong to the editor, including when printing from the iframe.
      style.media = 'screen';
      style.textContent =
        mode === 'Edit'
          ? '[data-anna-hover]{outline:1px solid #4186ff!important;outline-offset:-1px}' +
            (selected !== 'body' ? selected + '{outline:2px solid #8653d9!important;outline-offset:-2px}' : '')
          : '';
    }
    bind();
    el.addEventListener('load', bind);
    return () => {
      el.removeEventListener('load', bind);
    };
  }, [mode, selected, doc, playing]);
  if (app && playing)
    return (
      <div className="ds-page">
        <header>
          <button onClick={() => play(false)}>
            <MousePointer2 />
            Back to editor
          </button>
          <span>Running original app</span>
        </header>
        <InteractiveArtifact html={app} visible expanded={false} source={false} />
      </div>
    );
  return (
    <div className="ds-page" data-full={full}>
      <header>
        <div className="ds-tools">
          <button title="Edit" aria-label="Edit" aria-pressed={mode === 'Edit'} onClick={() => set('Edit')}>
            <MousePointer2 />
          </button>
          <button
            title="Pan canvas"
            aria-label="Pan canvas"
            aria-pressed={mode === 'Pan'}
            onClick={() => set('Pan')}
          >
            <Hand />
          </button>
          <button title="Comment" aria-label="Comment" onClick={() => comment(file.path + ' · ' + selected)}>
            <MessageSquare />
          </button>
          <button
            title="Draw"
            aria-label="Draw"
            aria-pressed={mode === 'Draw'}
            onClick={() => set(mode === 'Draw' ? 'Edit' : 'Draw')}
          >
            <Pencil />
          </button>
          {!!tweaks.length && (
            <button
              title="Tweaks"
              aria-label="Tweaks"
              aria-pressed={mode === 'Tweaks'}
              onClick={() => set(mode === 'Tweaks' ? 'Edit' : 'Tweaks')}
            >
              <SlidersHorizontal />
            </button>
          )}
          <button title="Reload" aria-label="Reload" onClick={reload}>
            <RotateCcw />
          </button>
          <button
            disabled={!past.length}
            aria-label="Undo edit"
            title="Undo edit"
            onClick={() => {
              redo([...future, rules]);
              save(past.at(-1)!);
              history(past.slice(0, -1));
            }}
          >
            <Undo2 />
          </button>
          <button
            disabled={!future.length}
            aria-label="Redo edit"
            title="Redo edit"
            onClick={() => {
              history([...past, rules]);
              save(future.at(-1)!);
              redo(future.slice(0, -1));
            }}
          >
            <Redo2 />
          </button>
        </div>
        <div className="ds-tools">
          {app && (
            <button title="Play original" aria-label="Play original" onClick={() => play(true)}>
              <Play />
            </button>
          )}
          {app && <Verification {...{onChecking, file, session, version, checks, requiredText, changeText, record, storage, reload}} dirty={Object.keys(rules).length > 0} />}
          <Choice
            label="Zoom"
            value={String(zoom)}
            options={['25', '50', '75', '100', '125', '150', '200']}
            change={(v) => scale(Number(v))}
            format={(v) => v + '%'}
          />
          <button
            title={full ? 'Exit' : 'Present'}
            aria-label={full ? 'Exit' : 'Present'}
            onClick={() => present(!full)}
          >
            {full ? <Minimize /> : <Maximize />}
          </button>
          {app ? (
            request &&
            Object.keys(rules).length > 0 && (
              <button className="ds-send-edits" onClick={() => request(editRequest(file.path, body, rules))}>
                <ArrowUpToLine />
                Add edits to chat
              </button>
            )
          ) : (
            <button
              onClick={() =>
                void saveVisualArtifact(session, 'Design revision', doc)
                  .then(onCopy)
                  .catch((e) => fail(String(e)))
              }
            >
              Save copy
            </button>
          )}
          <Menu.Root>
            <Menu.Trigger aria-label="Export design" title="Export design">
              <Share />
            </Menu.Trigger>
            <Menu.Portal>
              <Menu.Content className="chat-context ds-menu" align="end" sideOffset={6} collisionPadding={8}>
                <Menu.Item
                  className="chat-context-item"
                  onSelect={() =>
                    void exportVisual(file.path.split('/').pop() || 'design', 'html', doc)
                      .then((ok) => fail(ok ? 'HTML saved' : ''))
                      .catch((e) => fail(String(e)))
                  }
                >
                  {app ? 'Export static HTML' : 'Export HTML'}
                </Menu.Item>
                <Menu.Item
                  className="chat-context-item"
                  onSelect={() =>
                    void copyText(doc)
                      .then(() => fail('HTML copied'))
                      .catch((e) => fail(String(e)))
                  }
                >
                  {app ? 'Copy static HTML' : 'Copy HTML'}
                </Menu.Item>
                <Menu.Item className="chat-context-item" onSelect={() => frame.current?.contentWindow?.print()}>
                  Print / PDF
                </Menu.Item>
              </Menu.Content>
            </Menu.Portal>
          </Menu.Root>
        </div>
      </header>
      {app && !request && (
        <small>
          Local preview only. Source editing requires an unarchived chat with app tools and no attached project.
        </small>
      )}
      {error && (
        <p role="status">
          {error} <button onClick={preview}>Open original</button>
        </p>
      )}
      <div className="ds-frame">
        <div>
          <iframe
            title="Design canvas"
            ref={frame}
            sandbox="allow-same-origin allow-modals"
            srcDoc={doc}
            style={{
              width: 10000 / zoom + '%',
              height: 10000 / zoom + '%',
              transform: 'scale(' + zoom / 100 + ')',
            }}
          />
          {mode === 'Pan' && (
            <div
              className="ds-hit ds-pan"
              onPointerDown={(e) => e.currentTarget.setPointerCapture(e.pointerId)}
              onPointerMove={(e) => {
                if (e.currentTarget.hasPointerCapture(e.pointerId))
                  frame.current?.contentWindow?.scrollBy((-e.movementX * 100) / zoom, (-e.movementY * 100) / zoom);
              }}
              onWheel={(e) => frame.current?.contentWindow?.scrollBy(e.deltaX, e.deltaY)}
            />
          )}
          {mode === 'Edit' && (
            <div
              className="ds-hit"
              tabIndex={0}
              role="group"
              aria-label="Select an element. Use arrows to navigate, Enter to edit text."
              onMouseMove={(e) => showHover(pointAt(e))}
              onMouseLeave={() => showHover()}
              onClick={(e) => selectNode(pointAt(e))}
              onDoubleClick={() => textEditor.current?.select()}
              onKeyDown={(e) => {
                const el = frame.current?.contentDocument?.querySelector(selected);
                if (!el) return;
                if (e.key === 'Enter') {
                  textEditor.current?.select();
                  return;
                }
                const next =
                  e.key === 'ArrowDown'
                    ? el.firstElementChild
                    : e.key === 'ArrowUp'
                      ? el.parentElement
                      : e.key === 'ArrowLeft'
                        ? el.previousElementSibling
                        : e.key === 'ArrowRight'
                          ? el.nextElementSibling
                          : null;
                if (next && el.ownerDocument.body.contains(next)) {
                  e.preventDefault();
                  selectNode(next);
                  next.scrollIntoView({ block: 'nearest' });
                }
              }}
              onWheel={(e) => frame.current?.contentWindow?.scrollBy(e.deltaX, e.deltaY)}
            />
          )}
          {mode === 'Draw' && <Sketch marks={marks} save={draw} />}
        </div>
        {mode === 'Edit' && selected !== 'body' && (
          <aside>
            <header>
              <strong>{frame.current?.contentDocument?.querySelector(selected)?.localName}</strong>
              {selected.split('>').length > 2 && (
                <button onClick={() => pick(selected.slice(0, selected.lastIndexOf('>')))}>Select parent</button>
              )}
              <button aria-label="Deselect" title="Deselect" onClick={() => pick('body')}>
                ×
              </button>
            </header>
            {text !== undefined && (
              <label>
                Text
                <textarea
                  ref={textEditor}
                  aria-label="Element text"
                  value={rules[selected]?.$text ?? text}
                  onChange={(e) => update(selected, '$text', e.target.value)}
                />
              </label>
            )}
            {Object.entries({
              Typography: [
                'font-family',
                'font-size',
                'font-weight',
                'color',
                'text-align',
                'line-height',
                'letter-spacing',
              ],
              Size: ['width', 'height'],
              Layout: ['gap', 'flex-direction', 'justify-content'],
              Box: ['background-color', 'opacity', 'padding', 'margin', 'border', 'border-radius'],
            }).map(([group, props]) => (
              <section key={group}>
                <h3>{group}</h3>
                {props.map((prop) => (
                  <label key={prop}>
                    {prop}
                    <input
                      type={prop.endsWith('color') ? 'color' : 'text'}
                      placeholder={computed[prop] || 'CSS value'}
                      value={
                        rules[selected]?.[prop] ??
                        (prop.endsWith('color')
                          ? computed[prop]?.startsWith('#')
                            ? computed[prop]
                            : '#222222'
                          : '')
                      }
                      onChange={(e) => {
                        if (!/[;{}<>]/.test(e.target.value)) update(selected, prop, e.target.value);
                      }}
                    />
                  </label>
                ))}
              </section>
            ))}
          </aside>
        )}
        {mode === 'Tweaks' && (
          <aside>
            <h3>Tweaks</h3>
            {!tweaks.length && <p>No custom controls in this file. Select Edit to change styles.</p>}
            {tweaks.map((t) => (
              <label key={t.name}>
                {t.label}
                <Choice
                  label={t.label}
                  options={t.values}
                  value={rules[':root']?.[t.name] ?? t.initial}
                  change={(v) => update(':root', t.name, v)}
                />
              </label>
            ))}
          </aside>
        )}
      </div>
    </div>
  );
}
