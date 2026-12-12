import { useLayoutEffect, useRef, useState } from 'react';
import { liveBrowserAvailable, updateInteractiveArtifact } from '../desktop';
import { nativeViewOverlays } from './live-browser-panel';

export function InteractiveArtifact({ html, visible, expanded, source }: { html: string; visible: boolean; expanded: boolean; source: boolean }) {
  const frame = useRef<HTMLDivElement>(null);
  const [status, setStatus] = useState('Loading app…');
  const [error, setError] = useState('');
  const available = liveBrowserAvailable();

  // WKWebView is a native sibling above the entire workspace. Retire its old
  // hit area before the next layout, without destroying the running document.
  useLayoutEffect(() => {
    if (!available || !visible) return;
    return () => { void updateInteractiveArtifact(null).catch(() => {}); };
  }, [available, visible, expanded, source]);

  useLayoutEffect(() => {
    const element = frame.current;
    if (!element || !visible || !available) return;
    const id = crypto.randomUUID().replaceAll('-', '');
    let mounted = true;
    let pending = false;
    let hidden = true;
    let dirty = false;
    let installed = false;

    function sync() {
      if (!mounted) return;
      if (pending) { dirty = true; return; }
      dirty = false;
      const { x, y, width, height } = element!.getBoundingClientRect();
      const show = width >= 4 && height >= 4 && !document.hidden && !document.querySelector(nativeViewOverlays);
      if (!show && hidden) return;
      pending = true;
      hidden = !show;
      void updateInteractiveArtifact(show ? { id, html: installed ? undefined : html, frame: { x, y, width, height } } : null)
        .then(next => {
          if (!mounted || !next) return;
          installed = true;
          setStatus(next.loading ? 'Loading app…' : '');
          setError(next.error ?? '');
        })
        .catch(problem => {
          if (mounted) setError(String(problem));
        })
        .finally(() => {
          pending = false;
          if (dirty) sync();
        });
    }

    const resize = new ResizeObserver(sync);
    resize.observe(element);
    const layout = new MutationObserver(sync);
    const panel = element.closest('.artifact-panel');
    if (panel) layout.observe(panel, { attributes: true, attributeFilter: ['data-expanded'] });
    if (element.parentElement) layout.observe(element.parentElement, { attributes: true, attributeFilter: ['hidden'] });
    const timer = window.setInterval(sync, 200);
    sync();
    return () => {
      mounted = false;
      resize.disconnect();
      layout.disconnect();
      window.clearInterval(timer);
      void updateInteractiveArtifact(null, id).catch(() => {});
    };
  }, [html, available, visible]);

  return <>
    {!available ? <p className="subtle preview-message">Interactive preview is available on macOS.</p>
      : error ? <p className="activity-error" role="alert">{error}</p>
      : status ? <p className="subtle preview-message" role="status">{status}</p> : null}
    <div className="design-stage" ref={frame} role="region" aria-label="Interactive app" />
  </>;
}
