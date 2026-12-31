import { useEffect, useEffectEvent, useRef, useState } from 'react';
import type { PreviewRect } from '../desktop';
import type { PreviewNavigationKind } from '../preview-navigation';

export const previewSizes = { desktop: { width: 1365, height: 900 }, mobile: { width: 390, height: 844 } };
export type PreviewDevice = 'fit' | keyof typeof previewSizes;
export type PreviewElement = {
  selector: string; tag: string; label: string; text: string; path: string;
  width: number; height: number; scrollX: number; scrollY: number; rect: PreviewRect;
};

export function previewPickerSecret() {
  return (window as Window & { __AGENT_HARNESS_PREVIEW_PICKER__?: string }).__AGENT_HARNESS_PREVIEW_PICKER__;
}

export function PreviewViewport({ url, revision, device, selecting, selected, onNavigate, onSelect, onCancel, onError }: {
  url: string; revision: number; device: PreviewDevice; selecting: boolean; selected?: PreviewRect;
  onNavigate: (url: string, kind: PreviewNavigationKind, revision: number) => void;
  onSelect: (element: PreviewElement, crop: PreviewRect) => void; onCancel: () => void; onError: (message: string) => void;
}) {
  const stage = useRef<HTMLDivElement>(null);
  const frame = useRef<HTMLIFrameElement>(null);
  const [availableWidth, setAvailableWidth] = useState(0);
  const [loadCount, setLoadCount] = useState(0);
  const [hover, setHover] = useState<PreviewRect>();
  // The fit view follows the dock through CSS. Fixed devices keep their real CSS viewport.
  const fixed = device === 'fit' ? null : previewSizes[device];
  const scale = fixed ? Math.min(1, availableWidth / fixed.width) : 1;
  const frameSize = fixed ? { width: fixed.width * scale, height: fixed.height * scale } : undefined;
  const outline = selecting ? hover : selected;

  useEffect(() => {
    const element = stage.current;
    if (!element) return;
    const observer = new ResizeObserver(([entry]) => {
      // Keep the frame mounted when its tab is hidden and reports zero width.
      if (entry.contentRect.width > 0) setAvailableWidth(entry.contentRect.width);
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const lastLoadedRevision = useRef<number | null>(null);
  const reportRoute = useEffectEvent((data: { url?: unknown; kind?: unknown }, version: number) => {
    if (version !== revision || typeof data?.url !== 'string') return;
    if (data.kind === 'ready') {
      // A redirect during a toolbar navigation updates its entry. Document links add an entry.
      const kind = lastLoadedRevision.current === revision ? 'push' : 'replace';
      lastLoadedRevision.current = revision;
      onNavigate(data.url, kind, version);
    } else if (data.kind === 'push' || data.kind === 'replace' || data.kind === 'pop') {
      onNavigate(data.url, data.kind, version);
    }
  });

  useEffect(() => {
    const target = frame.current?.contentWindow;
    const secret = previewPickerSecret();
    if (!secret || !target || !loadCount) return;

    const channel = new MessageChannel();
    channel.port1.onmessage = ({ data }) => reportRoute(data, revision);
    target.postMessage({ type: 'agent-harness:observe-preview', secret }, new URL(url).origin, [channel.port2]);
    return () => { channel.port1.close(); };
  }, [loadCount, revision, url]);

  const onMessage = useEffectEvent((event: MessageEvent, ready: () => void) => {
    const data = event.data;
    if (data?.type === 'ready') { setHover(undefined); ready(); }
    if (data?.type === 'cancel') onCancel();
    if (data?.type === 'hover' && validRect(data.rect)) setHover(data.rect);
    if (data?.type !== 'selected') return;
    if (!validElement(data.element) || !frame.current || !stage.current) {
      onError('This element could not be selected. Try another part of the preview.');
      onCancel();
      return;
    }
    const crop = previewCrop(data.element.rect, frame.current.getBoundingClientRect(), stage.current.getBoundingClientRect(), scale);
    if (crop.width < 4 || crop.height < 4) {
      onError('The selected element is outside the visible preview.');
      onCancel();
      return;
    }
    onSelect(data.element, crop);
  });

  useEffect(() => {
    const target = frame.current?.contentWindow;
    const secret = previewPickerSecret();
    if (!selecting || !secret || !target || !loadCount) return;

    const channel = new MessageChannel();
    const timeout = window.setTimeout(() => {
      cancelPick();
      reportUnavailable();
    }, 1400);
    channel.port1.onmessage = event => onMessage(event, () => window.clearTimeout(timeout));
    target.postMessage({ type: 'agent-harness:pick-element', secret }, new URL(url).origin, [channel.port2]);

    function escape(event: KeyboardEvent) {
      if (event.key === 'Escape') {
        event.preventDefault();
        cancelPick();
      }
    }
    window.addEventListener('keydown', escape);
    return () => {
      window.clearTimeout(timeout);
      window.removeEventListener('keydown', escape);
      channel.port1.postMessage('stop');
      channel.port1.close();
    };
  }, [selecting, loadCount, url]);

  const cancelPick = useEffectEvent(() => onCancel());
  const reportUnavailable = useEffectEvent(() => onError('Selection is unavailable on this page. Reload the local preview and try again.'));

  return <div ref={stage} className="live-preview-stage" data-fit={!fixed || undefined} data-selecting={selecting || undefined}>
    {scale > 0 && <div className="live-preview-frame" style={frameSize}>
      <iframe ref={frame} key={revision} title="Running application" src={url} sandbox="allow-scripts allow-same-origin allow-forms"
        referrerPolicy="no-referrer" style={fixed ? { ...fixed, transform: `scale(${scale})` } : undefined}
        onLoad={() => { setLoadCount(value => value + 1); setHover(undefined); }} />
      {outline && <div className="preview-element-outline" aria-hidden="true" style={{
        left: outline.x * scale, top: outline.y * scale, width: outline.width * scale, height: outline.height * scale,
      }} />}
    </div>}
  </div>;
}

function validRect(value: unknown): value is PreviewRect {
  if (!value || typeof value !== 'object') return false;
  const rect = value as PreviewRect;
  return [rect.x, rect.y, rect.width, rect.height].every(number => Number.isFinite(number) && Math.abs(number) < 1_000_000)
    && rect.width > 0 && rect.height > 0;
}

function validElement(value: unknown): value is PreviewElement {
  if (!value || typeof value !== 'object') return false;
  const element = value as PreviewElement;
  return [
    [element.selector, 700], [element.tag, 60], [element.label, 160], [element.text, 240], [element.path, 1024],
  ].every(([value, max]) => typeof value === 'string' && value.length <= Number(max))
    && element.path.startsWith('/') && !/[\r\n]/u.test(element.path)
    && [element.width, element.height, element.scrollX, element.scrollY].every(Number.isFinite)
    && validRect(element.rect);
}

function previewCrop(element: PreviewRect, frame: DOMRect, stage: DOMRect, scale: number): PreviewRect {
  const padding = 44;
  const x = Math.ceil(Math.max(0, frame.left, stage.left, frame.left + element.x * scale - padding));
  const y = Math.ceil(Math.max(0, frame.top, stage.top, frame.top + element.y * scale - padding));
  const right = Math.floor(Math.min(window.innerWidth, frame.right, stage.right, frame.left + (element.x + element.width) * scale + padding));
  const bottom = Math.floor(Math.min(window.innerHeight, frame.bottom, stage.bottom, frame.top + (element.y + element.height) * scale + padding));
  return { x, y, width: right - x, height: bottom - y };
}
