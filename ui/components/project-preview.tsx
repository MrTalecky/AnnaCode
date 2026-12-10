import { invoke } from '@tauri-apps/api/core';
import { useEffect, useRef, useState } from 'react';
import { ChevronLeft, ChevronRight } from 'lucide-react';
import type { PDFDocumentProxy, PDFDocumentLoadingTask, RenderTask } from 'pdfjs-dist';
import workerUrl from 'pdfjs-dist/legacy/build/pdf.worker.min.mjs?url';
import { Button } from './arc/button/button';
import type { ProjectFileLocation } from './project-editor-menu';

const imageMime: Record<string, string> = {
  png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif',
  webp: 'image/webp', avif: 'image/avif', svg: 'image/svg+xml',
};
const extension = (path: string) => path.split('.').at(-1)?.toLowerCase() ?? '';

async function readFile(location: ProjectFileLocation, path = location.path) {
  return invoke<ArrayBuffer>('read_project_preview', { ...location, path });
}

function assetPath(documentPath: string, value: string) {
  const relative = value.trim();
  if (!relative || /^(?:[a-z][a-z\d+.-]*:|[\\/]|#)/i.test(relative)) return;
  try {
    const origin = 'https://worktree.invalid';
    const base = documentPath.split('/').map(encodeURIComponent).join('/');
    const normalized = new URL(relative, origin + '/' + base);
    if (normalized.origin !== origin) return;
    return normalized.pathname.slice(1).split('/').map(segment => {
      const decoded = decodeURIComponent(segment);
      if (decoded.includes('/') || decoded.includes('\\')) throw Error('Unsupported asset path');
      return decoded;
    }).join('/');
  } catch { return; }
}

function assetDataUrl(type: string, bytes: ArrayBuffer) {
  const view = new Uint8Array(bytes);
  let binary = '';
  for (let offset = 0; offset < view.length; offset += 16384) {
    binary += String.fromCharCode(...view.subarray(offset, offset + 16384));
  }
  return 'data:' + type + ';base64,' + btoa(binary);
}

async function htmlPreview(location: ProjectFileLocation, html: string) {
  const page = document.implementation.createHTMLDocument();
  page.documentElement.innerHTML = html;
  // This is a static preview. Prevent document navigation and embedding even in a sandbox.
  page.querySelectorAll('script, iframe, frame, frameset, object, embed, base, meta, audio, video, source')
    .forEach(element => element.remove());
  page.querySelectorAll('a, area').forEach(element => {
    const href = element.getAttribute('href');
    if (!href?.startsWith('#')) element.removeAttribute('href');
    element.removeAttribute('ping');
  });
  page.querySelectorAll('form').forEach(element => element.removeAttribute('action'));
  for (const element of page.querySelectorAll('svg a')) element.removeAttribute('xlink:href');

  const assets = [...page.querySelectorAll('link, img')];
  await Promise.all(assets.map(async (element, index) => {
    if (element instanceof HTMLImageElement) element.removeAttribute('srcset');
    const attr = element instanceof HTMLImageElement ? 'src' : 'href';
    const value = element.getAttribute(attr) ?? '';
    element.removeAttribute(attr);
    if (index >= 16) return;
    const path = assetPath(location.path, value);
    try {
      if (element instanceof HTMLLinkElement && element.relList.contains('stylesheet') && path && extension(path) === 'css') {
        const css = new TextDecoder().decode(await readFile(location, path));
        const style = page.createElement('style');
        style.textContent = css.replace(/<\/style/giu, '<\\/style');
        if (element.media) style.media = element.media;
        element.replaceWith(style);
      } else if (element instanceof HTMLImageElement) {
        if (value.startsWith('data:image/')) element.src = value;
        else if (path && Object.hasOwn(imageMime, extension(path))) {
          element.src = assetDataUrl(imageMime[extension(path)], await readFile(location, path));
        }
      }
    } catch { /* Missing or unsupported resources stay unavailable in the preview. */ }
  }));
  const csp = page.createElement('meta');
  csp.httpEquiv = 'Content-Security-Policy';
  csp.content = "default-src 'none'; img-src data:; style-src 'unsafe-inline'; form-action 'none'; base-uri 'none'";
  page.head.prepend(csp);
  return '<!doctype html>' + page.documentElement.outerHTML;
}

export function ProjectHtmlPreview({ location }: { location: ProjectFileLocation }) {
  const [html, setHtml] = useState('');
  const [error, setError] = useState('');
  const { sessionId, project, workingPath, path } = location;
  useEffect(() => {
    let current = true;
    const file = { sessionId, project, workingPath, path };
    void readFile(file)
      .then(bytes => htmlPreview(file, new TextDecoder().decode(bytes)))
      .then(result => { if (current) setHtml(result); })
      .catch(reason => { if (current) setError(String(reason)); });
    return () => { current = false; };
  }, [sessionId, project, workingPath, path]);

  if (error) return <p className="activity-error" role="alert">{error}</p>;
  return html ? <iframe className="project-html-preview" title="Local HTML preview" sandbox="" srcDoc={html}/>
    : <p className="changes-meta" role="status">Loading HTML…</p>;
}

export function ProjectPdfPreview({ location }: { location: ProjectFileLocation }) {
  return <PdfPreview {...location} />;
}

export function ArtifactPdfPreview({ data }: { data: string }) {
  return <PdfPreview data={data} />;
}

type PdfSource = ProjectFileLocation & { data?: never }
  | { data: string; sessionId?: never; project?: never; workingPath?: never; path?: never };

function PdfPreview({ data, sessionId, project, workingPath, path }: PdfSource) {
  const [doc, setDoc] = useState<PDFDocumentProxy>();
  const [page, setPage] = useState(1);
  const [painted, setPainted] = useState(0);
  const [error, setError] = useState('');
  const display = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let active = true;
    let task: PDFDocumentLoadingTask | undefined;
    setDoc(undefined);
    setPage(1);
    setPainted(0);
    setError('');
    async function load() {
      const [{ getDocument, GlobalWorkerOptions }, bytes] = await Promise.all([
        import('pdfjs-dist/legacy/build/pdf.mjs'),
        data === undefined
          ? readFile({ sessionId, project, workingPath, path }).then(bytes => new Uint8Array(bytes))
          : Uint8Array.from(atob(data), character => character.charCodeAt(0)),
      ]);
      if (!active) return;
      GlobalWorkerOptions.workerSrc = workerUrl;
      task = getDocument({ data: bytes, useWasm: false, enableXfa: false,
        disableAutoFetch: true, useWorkerFetch: false, isOffscreenCanvasSupported: false });
      const result = await task.promise;
      if (active) setDoc(result);
    }
    void load().catch(reason => { if (active) setError(String(reason)); });
    return () => { active = false; void task?.destroy().catch(() => {}); };
  }, [data, sessionId, project, workingPath, path]);

  useEffect(() => {
    if (!doc) return;
    let active = true;
    let render: RenderTask | undefined;
    async function draw() {
      const pdfPage = await doc!.getPage(page);
      if (!active || !display.current) return;
      const original = pdfPage.getViewport({ scale: 1 });
      const viewport = pdfPage.getViewport({ scale: Math.min(2, 1800 / Math.max(original.width, original.height)) });
      const surface = document.createElement('canvas');
      surface.width = Math.ceil(viewport.width);
      surface.height = Math.ceil(viewport.height);
      surface.setAttribute('role', 'img');
      surface.setAttribute('aria-label', 'PDF page ' + page);
      render = pdfPage.render({ canvas: surface, viewport });
      await render.promise;
      if (active) {
        display.current?.replaceChildren(surface);
        setPainted(page);
      }
    }
    void draw().catch(reason => { if (active) setError(String(reason)); });
    return () => { active = false; render?.cancel(); };
  }, [doc, page]);

  return <section className="project-pdf-preview" aria-label="Local PDF preview">
    {doc && <nav aria-label="PDF pages">
      <Button variant="ghost" size="sm" aria-label="Previous PDF page" disabled={page === 1}
        onClick={() => { setError(''); setPage(page - 1); }}><ChevronLeft size={16}/></Button>
      <span>{page} / {doc.numPages}</span>
      <Button variant="ghost" size="sm" aria-label="Next PDF page" disabled={page === doc.numPages}
        onClick={() => { setError(''); setPage(page + 1); }}><ChevronRight size={16}/></Button>
    </nav>}
    {error ? <p className="activity-error" role="alert">{error}</p>
      : painted !== page && <p className="changes-meta" role="status">Loading PDF page…</p>}
    <div ref={display} className="project-pdf-canvas" hidden={painted !== page}/>
  </section>;
}
