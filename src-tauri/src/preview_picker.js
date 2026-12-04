function installPreviewPicker(secret) {
  if (window === window.top) {
    if (location.protocol === 'tauri:' && location.hostname === 'localhost') {
      Object.defineProperty(window, '__AGENT_HARNESS_PREVIEW_PICKER__', { value: secret });
    }
    return;
  }
  if (window.parent !== window.top || location.protocol !== 'http:' || location.hostname !== '127.0.0.1') return;

  let navigationPort;
  let lastUrl = location.href;
  function reportNavigation(kind) {
    const url = location.href;
    if (url === lastUrl) return;
    lastUrl = url;
    navigationPort?.postMessage({ kind, url });
  }
  for (const [method, kind] of [['pushState', 'push'], ['replaceState', 'replace']]) {
    const original = history[method];
    history[method] = function (...args) {
      const result = Reflect.apply(original, this, args);
      reportNavigation(kind);
      return result;
    };
  }
  window.addEventListener('popstate', () => reportNavigation('pop'));
  window.addEventListener('hashchange', () => reportNavigation('push'));

  let stop;
  window.addEventListener('message', event => {
    if (event.source !== window.parent || event.data?.secret !== secret || event.ports.length !== 1) return;
    const port = event.ports[0];
    if (event.data.type === 'agent-harness:observe-preview') {
      navigationPort?.close();
      navigationPort = port;
      lastUrl = location.href;
      port.postMessage({ kind: 'ready', url: lastUrl });
      return;
    }
    if (event.data.type !== 'agent-harness:pick-element') return;
    stop?.();

    const controller = new AbortController();
    const options = { capture: true, signal: controller.signal };
    let hovered;
    stop = () => {
      controller.abort();
      port.close();
    };
    port.onmessage = event => {
      if (event.data === 'stop') stop();
    };

    window.addEventListener('pointermove', event => {
      if (!event.isTrusted || event.target === hovered || !(event.target instanceof Element)) return;
      hovered = event.target;
      port.postMessage({ type: 'hover', rect: rectangle(hovered) });
    }, options);
    window.addEventListener('scroll', () => {
      if (hovered?.isConnected) port.postMessage({ type: 'hover', rect: rectangle(hovered) });
    }, options);
    window.addEventListener('keydown', event => {
      if (!event.isTrusted || event.key !== 'Escape') return;
      event.preventDefault();
      event.stopImmediatePropagation();
      port.postMessage({ type: 'cancel' });
      stop();
    }, options);
    window.addEventListener('pointerdown', event => {
      if (!event.isTrusted || event.button !== 0) return;
      event.preventDefault();
      event.stopImmediatePropagation();
    }, options);
    window.addEventListener('click', event => {
      if (!event.isTrusted || event.button !== 0 || !(event.target instanceof Element)) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      const element = event.target;
      const editable = element.closest('input, textarea, select, [contenteditable]:not([contenteditable="false"])');
      port.postMessage({
        type: 'selected',
        element: {
          selector: selector(element),
          tag: element.localName.slice(0, 60),
          label: (element.getAttribute('aria-label') || element.getAttribute('alt') || '').trim().slice(0, 160),
          text: editable ? '' : (element.innerText ?? element.textContent ?? '').trim().replace(/\s+/gu, ' ').slice(0, 240),
          path: location.pathname.slice(0, 1024),
          width: document.documentElement.clientWidth,
          height: document.documentElement.clientHeight,
          scrollX: window.scrollX,
          scrollY: window.scrollY,
          rect: rectangle(element),
        },
      });
      stop();
    }, options);
    port.postMessage({ type: 'ready' });
  });

  function rectangle(element) {
    const { x, y, width, height } = element.getBoundingClientRect();
    return { x, y, width, height };
  }

  function selector(element) {
    const parts = [];
    for (let node = element; node && parts.length < 12; node = node.parentElement) {
      if (node.id) {
        parts.unshift('#' + CSS.escape(node.id));
        break;
      }
      let index = 1;
      for (let sibling = node.previousElementSibling; sibling; sibling = sibling.previousElementSibling) {
        if (sibling.localName === node.localName) index++;
      }
      parts.unshift(CSS.escape(node.localName) + (node.parentElement ? `:nth-of-type(${index})` : ''));
    }
    return parts.join(' > ').slice(0, 700);
  }
}
