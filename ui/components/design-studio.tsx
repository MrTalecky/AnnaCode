import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import {
  Palette,
  Plus,
  Pencil,
  Hand,
  MousePointer2,
  Square,
  MoveUpRight,
  Type,
  BookOpen,
  Image,
  Folder,
  Undo2,
  Redo2,
  FileText,
} from 'lucide-react';
import {
  attachmentLimit,
  attachDroppedFiles,
  pickAttachments,
  previewArtifact,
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
type Mark = { tool: string; points: Point[]; text?: string };
type System = {
  name: string;
  accent: string;
  font: string;
  notes: string;
  published: boolean;
  logo?: string;
  review?: string;
};
type Project = {
  kind: string;
  system?: System;
  marks: Mark[];
  notes: string[];
  include: boolean;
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
      system: p.system && {
        ...p.system,
        logo: p.system.logo ? 'Local logo preview only, ask for image if needed' : undefined,
      },
      comments: p.notes,
      sketch,
      copies: p.copies?.map((c) => c.path),
      annotations: p.annotations,
    }).slice(0, 12000)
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
  const [kind, setKind] = useState('Prototype'),
    [style, setStyle] = useState('High fidelity'),
    [name, setName] = useState(''),
    [folder, setFolder] = useState(project || ''),
    [filter, setFilter] = useState('Recent'),
    [q, search] = useState('');
  const [issue, report] = useState('');
  const [systems, save] = useState<System[]>(() => read('systems', []));
  const [draft, edit] = useState<System>();
  const [tutorial, show] = useState(false);
  const examples = ['Pricing page', 'Mobile onboarding', 'Portfolio', 'Product launch'];
  const tabs = ['Recent', 'Your designs', 'Examples', 'Design systems'];
  const matches = (text: string) => text.toLowerCase().includes(q.toLowerCase());
  const list = chats
    .filter((c) => c.design && !c.archived && matches(c.title))
    .sort((a, b) => (b.updatedAt || 0) - (a.updatedAt || 0));
  function example(title: string) {
    setName(title);
    setKind('From template');
    setStyle(title);
  }
  return (
    <main className="ds ds-home">
      <aside>
        <h1>
          <Palette /> AnnaCode Design
        </h1>
        <nav>
          {['Prototype', 'Slide deck', 'From template', 'Other'].map((k) => (
            <button
              key={k}
              aria-pressed={kind === k}
              onClick={() => {
                setKind(k);
                setStyle(k === 'From template' ? examples[0] : 'High fidelity');
              }}
            >
              {k}
            </button>
          ))}
        </nav>
        <form
          onSubmit={(e) => {
            e.preventDefault();
            if (name.trim())
              start(name.trim(), folder, {
                ...initial,
                kind:
                  kind === 'Prototype'
                    ? style + ' prototype'
                    : kind === 'From template'
                      ? 'Template: ' + style
                      : kind,
                system: systems.find((s) => s.published),
              });
          }}
        >
          <h2>New {kind === 'From template' ? 'design' : kind.toLowerCase()}</h2>
          <input
            aria-label="Project name"
            placeholder="Project name"
            required
            maxLength={100}
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
          {kind === 'Prototype' && (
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
          )}
          {kind === 'From template' && (
            <select aria-label="Template" value={style} onChange={(e) => setStyle(e.target.value)}>
              {examples.map((t) => (
                <option key={t}>{t}</option>
              ))}
            </select>
          )}
          <select aria-label="Design project" value={folder} onChange={(e) => setFolder(e.target.value)}>
            <option value="">Local design</option>
            {projects.map((t) => (
              <option key={t}>{t}</option>
            ))}
          </select>
          <button className="ds-primary" disabled={!name.trim()}>
            <Plus /> Create
          </button>
        </form>
        <p>Saved on this device</p>
        <section>
          <p>Reuse brand colors, typography and visual guidelines across projects.</p>
          <button
            className="ds-primary"
            onClick={() => {
              setFilter(tabs[3]);
              edit({ name: '', accent: '#bf5939', font: 'Georgia', notes: '', published: true });
            }}
          >
            Set up design system
          </button>
        </section>
      </aside>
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
          <input
            type="search"
            aria-label="Search designs"
            placeholder="Search…"
            value={q}
            onChange={(e) => search(e.target.value)}
          />
        </header>
        {draft ? (
          <form
            onSubmit={(e) => {
              e.preventDefault();
              const next = [
                draft,
                ...systems
                  .filter((s) => s.name !== draft.name)
                  .map((s) => (draft.published ? { ...s, published: false } : s)),
              ];
              try {
                localStorage.setItem(key('systems'), JSON.stringify(next));
              } catch {
                report('Storage full. Choose a smaller logo.');
                return;
              }
              report('');
              save(next);
              edit(undefined);
            }}
          >
            <h2>Review draft design system</h2>
            <label>
              Name
              <input required value={draft.name} onChange={(e) => edit({ ...draft, name: e.target.value })} />
            </label>
            {issue && <p role="alert">{issue}</p>}
            <label>
              Logo
              <input
                type="file"
                accept="image/png,image/jpeg,image/webp"
                onChange={(e) => {
                  const file = e.target.files?.[0];
                  if (!file) return;
                  if (file.size > 250000 || !['image/png', 'image/jpeg', 'image/webp'].includes(file.type)) {
                    report('Use PNG, JPEG or WebP under 250 KB.');
                    return;
                  }
                  const reader = new FileReader();
                  reader.onload = () => edit((old) => old && { ...old, logo: String(reader.result) });
                  reader.readAsDataURL(file);
                  report('');
                }}
              />
            </label>
            {draft.logo && (
              <div className="ds-pair">
                {['#121212', '#fff'].map((bg) => (
                  <img
                    key={bg}
                    style={{ width: '100%', height: 124, objectFit: 'contain', padding: 12, background: bg }}
                    src={draft.logo}
                    alt="Logo contrast check"
                  />
                ))}
              </div>
            )}
            <label>
              Brand accent
              <input
                type="color"
                value={draft.accent}
                onChange={(e) => edit({ ...draft, accent: e.target.value })}
              />
            </label>
            <label>
              Typography
              <select value={draft.font} onChange={(e) => edit({ ...draft, font: e.target.value })}>
                {['Georgia', 'Helvetica', 'Arial', 'system-ui', 'monospace'].map((f) => (
                  <option key={f}>{f}</option>
                ))}
              </select>
            </label>
            <div className="ds-pair" style={{ fontFamily: draft.font, color: draft.accent, fontSize: 26 }}>
              <b>{draft.name || 'Aa'}</b>
              <b style={{ background: '#171717' }}>{draft.name || 'Aa'}</b>
            </div>
            <textarea
              placeholder="Brand guidelines"
              aria-label="Brand guidelines"
              value={draft.notes}
              onChange={(e) => edit({ ...draft, notes: e.target.value })}
            />
            <nav>
              {['Looks good', 'Needs work'].map((review) => (
                <button
                  type="button"
                  key={review}
                  aria-pressed={draft.review === review}
                  onClick={() => edit({ ...draft, review })}
                >
                  {review}
                </button>
              ))}
            </nav>
            <label>
              <input
                type="checkbox"
                checked={draft.published}
                onChange={(e) => edit({ ...draft, published: e.target.checked })}
              />{' '}
              Use for new designs
            </label>
            <button className="ds-primary">Save system</button>
          </form>
        ) : (
          <div className="ds-cards">
            {filter === 'Recent' && matches('Quick tutorial') && (
              <button onClick={() => show(!tutorial)}>
                <BookOpen />
                <strong>Learn about Design</strong>
                {tutorial
                  ? 'Name a project, choose fidelity and create it. Sketch your layout, then describe it in chat. Open the resulting HTML to refine it.'
                  : 'Quick tutorial'}
              </button>
            )}
            {filter === tabs[3]
              ? systems
                  .filter((s) => matches(s.name))
                  .map((s) => (
                    <button key={s.name} onClick={() => edit(s)}>
                      <Palette style={{ color: s.accent }} />
                      {s.name}
                      {s.published ? ' · Default' : ''}
                    </button>
                  ))
              : filter === 'Examples'
                ? examples.filter(matches).map((t) => (
                    <button key={t} onClick={() => example(t)}>
                      <FileText />
                      {t}
                    </button>
                  ))
                : list.slice(0, filter === 'Recent' ? 12 : undefined).map((c) => (
                    <button key={c.id} onClick={() => open(c.id)}>
                      <Palette />
                      <strong>{c.title}</strong>
                      {read(c.id, initial).kind}
                    </button>
                  ))}
          </div>
        )}
      </section>
    </main>
  );
}
export function initDesign(id: string, p: Project) {
  localStorage.setItem(key(id), JSON.stringify(p));
}

function Sketch({ marks, save }: { marks: Mark[]; save: (marks: Mark[]) => void }) {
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
    <div className="ds-sketch">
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
          aria-label="Redo"
          disabled={!redo.length}
          onClick={() => {
            save([...marks, redo.at(-1)!]);
            stash(redo.slice(0, -1));
          }}
        >
          <Redo2 />
        </button>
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
                strokeWidth="3"
                markerEnd={m.tool === 'Arrow' ? 'url(#ds-arrow)' : undefined}
              />
            ),
          )}
        </g>
      </svg>
    </div>
  );
}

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
  const [p, set] = useState(() => read(chat.id, initial)),
    [tab, go] = useState('Design Files'),
    [error, fail] = useState(''),
    [note, type] = useState(''),
    [comments, toggle] = useState(false);
  const files = Array.from(
    new Map(chat.entries.flatMap((e) => (e.kind === 'artifact' ? [[e.file.path, e.file] as const] : []))).values(),
  );

  for (const copy of p.copies ?? []) if (!files.some((f) => f.path === copy.path)) files.push(copy);
  const latest = chat.artifactPreview;
  if (latest && !files.some((item) => item.path === latest.path)) files.push(latest);
  const file = files.find((f) => f.path === tab);
  useEffect(() => {
    if (latest && /\.html?$/i.test(latest.path)) go(latest.path);
  }, [latest?.path]);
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
          <button aria-label="Back to designs" onClick={back}>
            <Palette />
          </button>
          <strong>{chat.title}</strong>
        </header>
        <nav>
          <button aria-pressed={!comments} onClick={() => toggle(false)}>
            Chat
          </button>
          <button aria-pressed={comments} onClick={() => toggle(true)}>
            Comments ({p.notes.length})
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
                <h2>Start with context</h2>
                <p>Give your design a starting point.</p>
                <select
                  aria-label="Design System"
                  value={p.system?.name || ''}
                  onChange={(e) =>
                    set({ ...p, system: read<System[]>('systems', []).find((s) => s.name === e.target.value) })
                  }
                >
                  <option value="">Design System</option>
                  {read<System[]>('systems', []).map((s) => (
                    <option key={s.name}>{s.name}</option>
                  ))}
                </select>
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
                <button onClick={() => void add()}>
                  <Image /> Add screenshot
                </button>
                <button onClick={attach}>
                  <Folder /> {chat.folder ? 'Change codebase' : 'Attach codebase'}
                </button>
                <button
                  onClick={() => {
                    change({ prompt: chat.prompt + '\nFigma reference: ' });
                    document.querySelector<HTMLElement>('.ds-work [aria-label="Task"]')?.focus();
                  }}
                >
                  Add Figma link
                </button>
              </div>
            )}
            <div className="ds-tags">
              {p.kind}{' '}
              {p.marks.length > 0 && (
                <button aria-pressed={p.include} onClick={() => set({ ...p, include: !p.include })}>
                  {p.include ? '✓' : '+'} Sketch
                </button>
              )}
            </div>
            {children}
          </>
        )}
      </aside>
      <section>
        <header>
          <button aria-pressed={tab === 'Design Files'} onClick={() => go('Design Files')}>
            Design Files
          </button>
          {(p.marks.length > 0 || tab === 'Sketch') && (
            <button aria-pressed={tab === 'Sketch'} onClick={() => go('Sketch')}>
              Sketch
            </button>
          )}
          {file && <button onClick={() => go('Design Files')}>{file.path} ×</button>}
        </header>
        {tab === 'Sketch' ? (
          <>
            <nav>
              <button onClick={() => go('Design Files')}>Save sketch</button>
            </nav>
            <Sketch marks={p.marks} save={(marks) => set({ ...p, marks, include: true })} />
          </>
        ) : file ? (
          <Page
            key={file.path}
            file={file}
            session={chat.id}
            onCopy={(copy) => {
              set((current) => ({ ...current, copies: [...(current.copies ?? []), copy] }));
              go(copy.path);
            }}
            revision={chat.entries.length}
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
              <button onClick={() => go('Sketch')}>
                <Pencil /> {p.marks.length ? 'Open sketch' : 'New sketch'}
              </button>
              <button
                onClick={() =>
                  navigator.clipboard
                    .readText()
                    .then((text) => change({ prompt: chat.prompt + text }))
                    .catch(() => fail('Paste into the composer with ⌘V.'))
                }
              >
                Paste
              </button>
            </header>
            <div className="ds-browser">
              <div className="ds-files">
                {!files.length && !p.marks.length ? (
                  <section>
                    <h2>Creations will appear here</h2>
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
            <footer>Drop images or documents here to attach them to your next message.</footer>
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

function Page({
  file,
  session,
  onCopy,
  revision,
  comment,
  preview,
  draw,
  marks,
}: {
  file: Artifact;
  session: string;
  onCopy: (file: Artifact) => void;
  marks: Mark[];
  draw: (m: Mark[]) => void;
  revision: number;
  comment: (target: string) => void;
  preview: () => void;
}) {
  const [app, setApp] = useState('');
  const [html, load] = useState(''),
    [mode, set] = useState(''),
    [zoom, scale] = useState(100),
    [error, fail] = useState(''),
    [full, present] = useState(false);
  const [selected, pick] = useState('body'),
    [refresh, reload] = useState(0);
  const storage = 'page:' + JSON.stringify([session, file.project, file.path]);
  type Rules = Record<string, Record<string, string>>;
  const [rules, apply] = useState<Rules>(() => read(storage, {})),
    [past, history] = useState<Rules[]>([]),
    [future, redo] = useState<Rules[]>([]);
  useEffect(() => {
    let active = true;
    previewArtifact(file)
      .then((data) => {
        if (!active) return;
        if (data.kind === 'text') load(data.content);
        else if (data.kind === 'interactive_app') setApp(data.content);
        else fail('Open the original artifact for its interactive preview.');
      })
      .catch((e) => {
        if (active) fail(String(e));
      });
    return () => {
      active = false;
    };
  }, [file.project, file.path, revision, refresh]);
  useEffect(() => {
    const esc = (e: KeyboardEvent) => {
      if (e.key === 'Escape') present(false);
    };
    window.addEventListener('keydown', esc);
    return () => window.removeEventListener('keydown', esc);
  }, []);
  const { body, tweaks } = useMemo(() => designSource(html), [html]);
  function save(next: Rules) {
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
  const css = Object.entries(rules)
    .map(
      ([selector, props]) =>
        selector +
        '{' +
        Object.entries(props)
          .map(([k, v]) => (v ? k + ':' + v + '!important;' : ''))
          .join('') +
        '}',
    )
    .join('')
    .replace(/</g, '');
  const doc =
    '<!doctype html><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src \'none\'; img-src data:; style-src \'unsafe-inline\'; form-action \'none\'"><meta name="viewport" content="width=device-width">' +
    body +
    '<style>' +
    css +
    '</style>';
  const frame = useRef<HTMLIFrameElement>(null);
  function hit(e: React.MouseEvent) {
    const el = frame.current,
      d = el?.contentDocument;
    if (!el || !d) return;
    const rect = el.getBoundingClientRect();
    let node = d.elementFromPoint(((e.clientX - rect.left) * 100) / zoom, ((e.clientY - rect.top) * 100) / zoom);
    const path: string[] = [];
    while (node && node !== d.body && node.parentElement) {
      path.unshift(':nth-child(' + (Array.from(node.parentElement.children).indexOf(node) + 1) + ')');
      node = node.parentElement;
    }
    if (node === d.body) pick(['body', ...path].join('>'));
  }
  useLayoutEffect(() => {
    const el = frame.current;
    if (!el) return;

    function bind() {
      const d = el!.contentDocument;
      if (!d?.head) return;
      let style = d.getElementById('ds-selection');
      if (!style) {
        style = d.createElement('style');
        style.id = 'ds-selection';
        d.head.append(style);
      }
      style.textContent = mode === 'Edit' ? selected + '{outline:2px solid #8653d9!important}' : '';
    }
    bind();
    el.addEventListener('load', bind);
    return () => {
      el.removeEventListener('load', bind);
    };
  }, [mode, selected, doc, refresh]);
  if (app)
    return (
      <div className="ds-page">
        <header>
          <button onClick={preview}>Open artifact controls</button>
        </header>
        <InteractiveArtifact html={app} visible expanded={false} source={false} />
      </div>
    );

  return (
    <div className="ds-page" data-full={full}>
      <header>
        <button aria-label="Reload" onClick={() => reload(refresh + 1)}>
          ↻
        </button>
        <button
          disabled={!past.length}
          aria-label="Undo edit"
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
          onClick={() => {
            history([...past, rules]);
            save(future.at(-1)!);
            redo(future.slice(0, -1));
          }}
        >
          <Redo2 />
        </button>
        {['Tweaks', 'Comment', 'Edit', 'Draw'].map((t) => (
          <button
            key={t}
            aria-pressed={mode === t}
            onClick={() => (t === 'Comment' ? comment(selected) : set(mode === t ? '' : t))}
          >
            {t}
          </button>
        ))}
        <select aria-label="Zoom" value={zoom} onChange={(e) => scale(+e.target.value)}>
          {[50, 75, 100, 125, 150].map((z) => (
            <option value={z} key={z}>
              {z}%
            </option>
          ))}
        </select>
        <button onClick={() => present(!full)}>{full ? 'Exit' : 'Present'}</button>
        <button
          disabled={!html}
          onClick={() =>
            void saveVisualArtifact(session, 'Design revision', doc)
              .then(onCopy)
              .catch((e) => fail(String(e)))
          }
        >
          Save copy
        </button>
        <button
          disabled={!html}
          onClick={() => {
            void exportVisual(file.path.split('/').pop() || 'design', 'html', doc)
              .then((ok) => fail(ok ? 'HTML saved' : ''))
              .catch((e) => fail(String(e)));
          }}
        >
          Export HTML
        </button>
        <button
          onClick={() =>
            copyText(doc)
              .then(() => fail('HTML copied'))
              .catch((e) => fail(String(e)))
          }
        >
          Copy HTML
        </button>
        <button onClick={() => frame.current?.contentWindow?.print()}>Print / PDF</button>
      </header>
      {error && (
        <p role="status">
          {error} <button onClick={preview}>Open original</button>
        </p>
      )}
      <div className="ds-frame">
        <div>
          <iframe
            key={refresh}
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
          {mode === 'Edit' && (
            <div
              className="ds-hit"
              onClick={hit}
              onWheel={(e) => frame.current?.contentWindow?.scrollBy(e.deltaX, e.deltaY)}
            />
          )}
          {mode === 'Draw' && <Sketch marks={marks} save={draw} />}
        </div>
        {mode === 'Edit' && (
          <aside>
            <h3>Click an element to edit</h3>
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
                      placeholder="CSS value"
                      value={rules[selected]?.[prop] ?? (prop.endsWith('color') ? '#222222' : '')}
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
                <select
                  value={rules[':root']?.[t.name] ?? t.initial}
                  onChange={(e) => update(':root', t.name, e.target.value)}
                >
                  {t.values.map((v) => (
                    <option key={v}>{v}</option>
                  ))}
                </select>
              </label>
            ))}
          </aside>
        )}
      </div>
    </div>
  );
}
