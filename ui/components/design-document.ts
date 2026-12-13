import { designSnapshot, previewArtifact, type Artifact } from '../desktop';
import { designSource } from './artifact-panel';

export type Rules = Record<string, Record<string, string>>;
export type Layout = ReturnType<typeof designSource> & { app?: string; storage: string };

// Keep a small, memory-only set of already rendered apps. Opening the gallery
// must never execute a project's JavaScript or launch a snapshot webview.
const snapshots = new Map<string, string>();

async function pageKey(file: Artifact, session: string, app?: string) {
  const id = [session, file.project, file.path];
  if (app) {
    const hash = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(app));
    id.push(Array.from(new Uint8Array(hash), (v) => v.toString(16).padStart(2, '0')).join(''));
  }
  return 'page:' + JSON.stringify(id);
}

export async function thumbnailHtml(file: Artifact, session: string, edits: (storage: string) => Rules) {
  const data = await previewArtifact(file);
  if (data.kind !== 'interactive_app' && data.kind !== 'text') return;
  const app = data.kind === 'interactive_app' ? data.content : undefined;
  const storage = await pageKey(file, session, app);
  const snapshot = snapshots.get(storage);
  const { body } = designSource(snapshot ?? data.content, !!app);
  const template = document.createElement('template');
  template.innerHTML = body;
  template.content.querySelectorAll('style,title,noscript').forEach(el => el.remove());
  if (!template.content.textContent?.trim() && !template.content.querySelector('img[src]')) return;
  // A raw app shell doesn't necessarily have the same structure as its snapshot.
  return renderDesign(body, app && !snapshot ? {} : edits(storage));
}

// Keep selectors scoped to a specific build. A rebuilt app may reuse a path
// for an entirely different element at the same DOM position.
export async function layoutFor(file: Artifact, session: string): Promise<Layout> {
  const data = await previewArtifact(file);
  if (data.kind !== 'interactive_app' && data.kind !== 'text')
    throw Error('This file cannot be edited on the canvas.');
  const app = data.kind === 'interactive_app' ? data.content : undefined;
  const html = app ? await designSnapshot(app) : data.content;
  const storage = await pageKey(file, session, app);
  if (app && html.length < 1_500_000) {
    snapshots.delete(storage);
    if (snapshots.size >= 8) snapshots.delete(snapshots.keys().next().value!);
    snapshots.set(storage, html);
  }
  return { ...designSource(html, !!app), app, storage };
}

export function editable(el: Element) {
  return (
    el.childElementCount === 0 &&
    /^(P|SPAN|H[1-6]|A|BUTTON|LI|LABEL|STRONG|EM|B|I|SMALL|DIV|TD|TH|BLOCKQUOTE|FIGCAPTION|SUMMARY|CODE|PRE)$/.test(
      el.tagName,
    )
  );
}

function original(body: string) {
  const d = document.implementation.createHTMLDocument();
  d.documentElement.innerHTML = body;
  return d;
}
export function editRequest(path: string, body: string, rules: Rules) {
  const d = original(body);
  const changes = Object.entries(rules).map(([selector, props]) => {
    const el = d.querySelector(selector);
    const before = el?.textContent?.trim().slice(0, 100) || '';
    const describe = Object.entries(props)
      .map(([k, v]) => (k === '$text' ? 'text' : k) + ' → ' + JSON.stringify(v))
      .join(', ');
    const target = el?.localName || selector;
    const unique =
      before &&
      Array.from(d.querySelectorAll(target)).filter((e) => e.textContent?.trim().startsWith(before)).length === 1;
    return '- ' + target + ' ' + JSON.stringify(before) + (unique ? '' : ' (' + selector + ')') + ' — ' + describe;
  });
  const slug = path
    .split('/')
    .pop()!
    .replace(/\.webapp\.html$/i, '');
  return (
    'Update the interactive app ' +
    JSON.stringify(slug) +
    ' in place. Preserve its behavior.\n' +
    changes.join('\n')
  );
}

export function renderDesign(body: string, rules: Rules) {
  let edited = body;
  if (Object.values(rules).some((rule) => rule.$text !== undefined)) {
    const d = original(body);
    for (const [selector, rule] of Object.entries(rules)) {
      if (rule.$text === undefined) continue;
      const node = d.querySelector(selector);
      if (node && editable(node)) node.textContent = rule.$text;
    }
    edited = d.head.innerHTML + d.body.outerHTML;
  }
  const css = Object.entries(rules)
    .map(
      ([selector, props]) =>
        selector +
        '{' +
        Object.entries(props)
          .filter(([k]) => k !== '$text')
          .map(([k, v]) => (v ? k + ':' + v + '!important;' : ''))
          .join('') +
        '}',
    )
    .join('')
    .replace(/</g, '');
  return (
    `<!doctype html><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; font-src data:; style-src 'unsafe-inline'; form-action 'none';base-uri 'none'"><meta name="viewport" content="width=device-width">` +
    edited +
    '<style>' +
    css +
    '</style>'
  );
}

// Reopen the saved artifact independently of the editor DOM and snapshot cache.
export async function verifySavedRender(file: Artifact, session: string, expected: string, criteria = '') {
  async function reopen() {
    const data = await previewArtifact(file);
    if (data.kind !== 'interactive_app') throw Error('Cannot read the saved interactive app.');
    if (await pageKey(file, session, data.content) !== expected)
      throw Error('Saved version changed. Reload the design before checking again.');
    return data.content;
  }
  const html = await designSnapshot(await reopen());
  const template = document.createElement('template');
  template.innerHTML = html;
  template.content.querySelectorAll('script,style,title,noscript,template').forEach(el => el.remove());
  template.content.querySelectorAll('[hidden]').forEach(node => node.remove());
  const text = template.content.textContent?.trim().replace(/\s+/g,' ') ?? '';
  const visuals = template.content.querySelectorAll('img,svg,canvas,input,button').length;
  if (!text && !visuals) throw Error('The saved app rendered an empty page.');
  await reopen();
  const phrases = criteria.split('\n').map(line=>line.trim().replace(/\s+/g,' ')).filter(Boolean);
  const missing = phrases.filter(phrase => !text.includes(phrase));
  if (missing.length) throw Error('Missing text: ' + missing.join(' · '));
  return (phrases.length ? phrases.length+' text checks passed · ' : '') + `Fresh render · ${text.length} text characters · ${visuals} visual or control elements`;
}
