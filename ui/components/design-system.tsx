import { useEffect, useRef, useState } from 'react';
import {
  BookOpen,
  Palette,
  Type,
  MoveHorizontal,
  Scan,
  Layers,
  Box,
  Image,
  Folder,
  FileUp,
  FolderCode,
  ChevronDown,
  Check,
} from 'lucide-react';
import * as Menu from '@radix-ui/react-dropdown-menu';
import { previewArtifact, type Artifact } from '../desktop';

export type System = {
  name: string;
  accent: string;
  font: string;
  fontFile?: string;
  notes: string;
  published: boolean;
  logo?: string;
  review?: string;
  colors?: string;
  spacing?: string;
  radius?: string;
  shadows?: string;
  components?: string;
  assets?: string;
  sources?: string[];
};
export const newSystem = (): System => ({
  name: '',
  accent: '#bf5939',
  font: 'Georgia',
  notes: '',
  published: false,
});
const sections = [
  ['Overview', BookOpen, 'notes', 'Describe the brand, its audience and accessibility requirements.'],
  ['Colors', Palette, 'colors', 'Palette and usage, one color per line'],
  ['Typography', Type, 'font', 'Font family'],
  ['Spacing', MoveHorizontal, 'spacing', 'Spacing scale, e.g. 4px 8px 16px 24px'],
  ['Corner radius', Scan, 'radius', 'Corner radii, e.g. 4px 8px 12px'],
  ['Shadows', Layers, 'shadows', 'Elevation and shadow values'],
  ['Components', Box, 'components', 'Component names, variants and usage'],
  ['Assets', Image, 'assets', 'Logo, illustrations and asset guidelines'],
] as const;

// Accept CSS variables and nested JSON tokens, including DTCG $value leaves.
function extract(raw: string) {
  const tokens: [string, string][] = [];
  if (raw.trimStart().startsWith('{')) {
    const visit = (v: unknown, path: string, depth: number) => {
      if (depth > 12 || tokens.length >= 150) return;
      if (typeof v === 'object' && v)
        for (const [k, item] of Object.entries(v)) visit(item, path + '.' + k, depth + 1);
      else if (typeof v === 'string' || typeof v === 'number') tokens.push([path.slice(1), String(v)]);
    };
    visit(JSON.parse(raw), '', 0);
  } else {
    for (const m of raw.matchAll(/([\w-]+)\s*:\s*([^;{}\n]+)/g)) {
      tokens.push([m[1], m[2].trim()]);
      if (tokens.length >= 150) break;
    }
  }
  const fields: Partial<System> = {};
  const grouped: Record<string, string[]> = {};
  for (const [name, value] of tokens) {
    const key = /shadow|elevation/i.test(name)
      ? 'shadows'
      : /radius|round/i.test(name)
        ? 'radius'
        : /spacing|space|gap|padding/i.test(name)
          ? 'spacing'
          : /component/i.test(name)
            ? 'components'
            : /color|palette/i.test(name) || /^#/.test(value)
              ? 'colors'
              : '';
    if (/font.*family|typography.*family/i.test(name) && !fields.font) fields.font = value.slice(0, 120);
    if (key === 'colors' && /^#[a-f\d]{6}$/i.test(value) && (!fields.accent || /primary|accent/i.test(name)))
      fields.accent = value;
    if (key) (grouped[key] ??= []).push(name + ' · ' + value);
  }
  for (const [k, v] of Object.entries(grouped)) Object.assign(fields, { [k]: v.join('\n').slice(0, 1200) });
  if (!Object.keys(fields).length)
    throw Error('No supported tokens found. Try CSS variables or a JSON token file.');
  return fields;
}
export function FontSample({ system }: { system: System }) {
  const [family, setFamily] = useState('');
  const [error, fail] = useState(false);
  useEffect(() => {
    setFamily('');
    fail(false);
    if (!system.fontFile) return;
    let active = true;
    const name = 'AnnaLocal' + crypto.randomUUID().replaceAll('-', '');
    const data = Uint8Array.from(atob(system.fontFile), c=>c.charCodeAt(0));
    const face = new FontFace(name, data);
    face.load().then(() => {
      if (!active) return;
      document.fonts.add(face);
      setFamily(name);
    }).catch(()=>{if (active) fail(true)});
    return () => {active = false; document.fonts.delete(face)};
  }, [system.fontFile]);
  return <span style={{fontFamily: family || system.font}}>{error ? 'Font unavailable' : 'Aa Бб 0123'}</span>;
}

export function SystemEditor({
  draft,
  edit,
  save,
  files = [],
  open,
}: {
  draft: System;
  edit: (d: System) => void;
  save: (d: System) => void;
  files?: Artifact[];
  open?: () => void;
}) {
  const tokenFile = useRef<HTMLInputElement>(null);
  const logoFile = useRef<HTMLInputElement>(null);
  const [index, show] = useState(0),
    [message, status] = useState('');
  const [title, Icon, key, hint] = sections[index];
  const patch = (data: Partial<System>) => {
    status('');
    edit({ ...draft, ...data });
  };
  const [proposal, offer] = useState<{ values: Partial<System>; name: string }>();
  async function parse(name: string, text: Promise<string>) {
    offer(undefined);
    try {
      offer({ name, values: extract(await text) });
      status('');
    } catch (e) {
      status(String(e));
    }
  }
  return (
    <div className="ds-system">
      <header>
        <Menu.Root>
          <Menu.Trigger>
            <Icon />
            {title} <small>{index + 1} of 8</small>
            <ChevronDown />
          </Menu.Trigger>
          <Menu.Portal>
            <Menu.Content className="chat-context ds-menu" align="start" sideOffset={6} collisionPadding={8}>
              {sections.map(([label, Glyph], i) => (
                <Menu.Item className="chat-context-item" key={label} onSelect={() => show(i)}>
                  <Glyph size={16} />
                  {label}
                  {index === i && <Check size={14} />}
                </Menu.Item>
              ))}
              {open && (
                <>
                  <Menu.Separator className="ds-menu-line" />
                  <Menu.Item className="chat-context-item" onSelect={open}>
                    <Folder size={16} />
                    Files · {files.length}
                  </Menu.Item>
                </>
              )}
            </Menu.Content>
          </Menu.Portal>
        </Menu.Root>
        <button
          className="ds-primary"
          disabled={!draft.name.trim()}
          onClick={() => {
            try {
              save(draft);
              status('Saved to Design systems');
            } catch (e) {
              status(String(e));
            }
          }}
        >
          Save system
        </button>
      </header>
      <section>
        <h2>{index === 0 ? 'Design system' : title}</h2>
        {index === 0 && (
          <>
            <label>
              Name
              <input
                placeholder="Untitled design system"
                value={draft.name}
                onChange={(e) => patch({ name: e.target.value })}
              />
            </label>
            <label>
              <input
                type="checkbox"
                checked={draft.published}
                onChange={(e) => patch({ published: e.target.checked })}
              />{' '}
              Use for new designs
            </label>
          </>
        )}
        {index === 1 && (
          <label>
            Brand accent{' '}
            <input type="color" value={draft.accent} onChange={(e) => patch({ accent: e.target.value })} />{' '}
            {draft.accent}
          </label>
        )}
        {index === 2 ? (
          <>
            <input aria-label="Typography" value={draft.font} onChange={(e) => patch({ font: e.target.value, fontFile: undefined })} />
            <label>Local font preview · up to 512 KB
              <input type="file" accept=".woff2,.woff,.ttf,.otf" onChange={async event=>{
                const file = event.target.files?.[0];
                event.target.value = '';
                if (!file) return;
                try {
                  if (file.size > 512*1024 || !/\.(woff2?|ttf|otf)$/i.test(file.name))
                    throw Error('Choose a WOFF, WOFF2, TTF or OTF file up to 512 KB.');
                  const bytes = await file.arrayBuffer();
                  await new FontFace('AnnaValidation', bytes).load();
                  const fontFile = btoa(Array.from(new Uint8Array(bytes), x=>String.fromCharCode(x)).join(''));
                  patch({font:file.name.replace(/\.[^.]+$/, ''), fontFile});
                } catch { status('Could not load font. Choose a valid font up to 512 KB.') }
              }}/>
            </label>
            <h2><FontSample system={draft}/></h2>
            {draft.fontFile && <button onClick={()=>patch({fontFile:undefined})}>Remove local font</button>}
          </>
        ) : (
          <label>
            {hint}
            <textarea
              aria-label={title + ' guidelines'}
              rows={6}
              value={draft[key] || ''}
              onChange={(e) => patch({ [key]: e.target.value })}
            />
          </label>
        )}
        {index === 1 && (
          <nav>
            {Array.from(new Set(draft.colors?.match(/#[a-f\d]{6}\b/gi))).map((color) => (
              <button key={color} onClick={() => patch({ accent: color })}>
                <i style={{ background: color }} />
                {color}
              </button>
            ))}
          </nav>
        )}
        {index === 7 && (
          <>
            <div className="ds-import">
              <button onClick={() => logoFile.current?.click()}><FileUp />{draft.logo ? 'Replace logo' : 'Upload logo'}</button>
              <small>PNG, JPEG or WebP · up to 512 KiB</small>
              <input hidden ref={logoFile} aria-label="Brand logo"
                type="file"
                accept="image/png,image/jpeg,image/webp"
                onChange={(e) => {
                  const f = e.target.files?.[0];
                  if (!f) return;
                  if (f.size > 512 * 1024 || !/^image\/(png|jpeg|webp)$/.test(f.type))
                    return status('Use PNG, JPEG or WebP up to 512 KiB.');
                  const reader = new FileReader();
                  reader.onload = () => patch({ logo: String(reader.result) });
                  reader.readAsDataURL(f);
                }}
              />
            </div>
            {draft.logo && (
              <div className="ds-pair">
                {['#121212', '#fff'].map((background) => (
                  <img
                    key={background}
                    style={{ width: '100%', height: 124, objectFit: 'contain', padding: 12, background }}
                    src={draft.logo}
                    alt="Logo contrast check"
                  />
                ))}
              </div>
            )}
          </>
        )}
        {index === 0 && (
          <>
            <h3>Import design tokens</h3>
            <div className="ds-import">
              <button onClick={() => tokenFile.current?.click()}><FileUp />Choose file</button>
              <small>CSS or JSON · up to 512 KiB</small>
            </div>
            <input hidden ref={tokenFile}
              aria-label="Import design tokens"
              type="file"
              accept=".css,.json"
              onChange={(e) => {
                const f = e.target.files?.[0];
                if (!f) return;
                if (f.size > 512 * 1024) return status('Choose a file up to 512 KiB.');
                void parse(f.name, f.text());
                e.target.value = '';
              }}
            />
            {files
              .filter((f) => /\.(css|html?|json)$/i.test(f.path))
              .map((f) => (
                <button
                  key={f.path}
                  onClick={() =>
                    void parse(
                      f.path,
                      previewArtifact(f).then((data) => {
                        if (data.kind !== 'text') throw Error('Open a static HTML, JSON or CSS file.');
                        return data.content;
                      }),
                    )
                  }
                >
                  Review tokens · {f.path.split('/').pop()}
                </button>
              ))}
            {proposal && (
              <article>
                <strong>{proposal.name}</strong>
                <pre>
                  {Object.entries(proposal.values)
                    .map(([k, v]) => k + ' · ' + v)
                    .join('\n')}
                </pre>
                <button
                  onClick={() => {
                    patch({
                      ...proposal.values,
                      sources: [...new Set([...(draft.sources || []), proposal.name])],
                    });
                    offer(undefined);
                  }}
                >
                  Apply matching fields
                </button>
                <button onClick={() => offer(undefined)}>Cancel</button>
              </article>
            )}
            {draft.sources?.map((name) => (
              <small key={name}>{name}</small>
            ))}
            <nav className="ds-review" aria-label="Design review">
              {['Looks good', 'Needs work'].map((review) => (
                <button key={review} aria-pressed={draft.review === review} onClick={() => patch({ review })}>
                  {review}
                </button>
              ))}
            </nav>
          </>
        )}
        {message && <p role="status">{message}</p>}
      </section>
    </div>
  );
}

export function Sources({
  system,
  upload,
  attach,
  folder,
}: {
  system: boolean;
  upload: () => void;
  attach: () => void;
  folder?: string;
}) {
  return (
    <>
      <h2>{system ? 'Start with your brand' : 'Start with context'}</h2>
      <p>{system ? 'Bring in logos, guidelines or design tokens.' : 'Add references to guide the first draft.'}</p>
      <button className="ds-upload" onClick={upload} title="Add screenshots, documents or design tokens">
        <FileUp /> Upload brand files
      </button>
      <button className="ds-folder" onClick={attach} title={folder || 'Choose a local project'}>
        <FolderCode />
        <span>
          {folder ? 'Change codebase' : 'Attach codebase'}
          {folder && <small>{folder}</small>}
        </span>
      </button>
    </>
  );
}
