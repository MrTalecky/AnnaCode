import { invoke } from '@tauri-apps/api/core';
import { FileText } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import type { ChatAttachment } from '../desktop';
import workerUrl from 'pdfjs-dist/legacy/build/pdf.worker.min.mjs?url';

type Preview = { type: string; data: string };
async function preview(sessionId: string, id: string): Promise<Preview> {
  const file = await invoke<Preview>('preview_attachment', {sessionId, id});
  if (file.type !== 'application/pdf') return file;
  const {getDocument, GlobalWorkerOptions} = await import('pdfjs-dist/legacy/build/pdf.mjs');
  GlobalWorkerOptions.workerSrc = workerUrl;
  const task = getDocument({ data: Uint8Array.from(atob(file.data), c => c.charCodeAt(0)), useWasm: false, useWorkerFetch: false });
  try {
    const page = await (await task.promise).getPage(1);
    const {width,height} = page.getViewport({scale: 1});
    const viewport = page.getViewport({scale: 260 / Math.max(width,height)});
    const canvas = document.createElement('canvas');
    canvas.width = Math.ceil(viewport.width); canvas.height = Math.ceil(viewport.height);
    await page.render({canvas,viewport}).promise;
    return { type: 'thumbnail', data: canvas.toDataURL() };
  } finally { await task.destroy(); }
}

export function AttachmentTile({file, sessionId}: {file: ChatAttachment; sessionId?: string}) {
  const [item, setItem] = useState<Preview>();
  const [error, setError] = useState('');
  const tile = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    if (!sessionId || !tile.current) return;
    let current = true;
    const observer = new IntersectionObserver(entries => {
      if (!entries.some(entry => entry.isIntersecting)) return;
      observer.disconnect();
      void preview(sessionId, file.id).then(result => { if (current) setItem(result); })
        .catch(reason => { if (current) setError(String(reason)); });
    });
    observer.observe(tile.current);
    return () => { current = false; observer.disconnect(); };
  }, [file.id,sessionId]);
  const image = item?.type === 'thumbnail' ? item.data : item?.type.startsWith('image/') ? 'data:'+item.type+';base64,'+item.data : undefined;
  return <span className="attachment-tile" ref={tile} title={error || file.projectPath || file.name}>
    {image ? <img src={image} alt={'Preview of '+file.name}/> : item?.type === 'text/plain'
      ? <span className="attachment-excerpt">{item.data}</span> : <FileText size={16} aria-hidden="true"/>}
    <span className="attachment-caption">{file.name}</span>
  </span>;
}
