import { useState } from 'react';

export type PreviewNavigationKind = 'push' | 'replace' | 'pop';

type History = {
  server?: string;
  entries: string[];
  index: number;
  frameUrl?: string;
  revision: number;
};

function start(server?: string): History {
  return { server, entries: server ? [server] : [], index: 0, frameUrl: server, revision: 0 };
}

export function previewRoute(input: string, current: string): string | undefined {
  const raw = input.trim();
  if (!raw || /[\u0000-\u001f\u007f\\]/u.test(raw)) return;
  const base = new URL(current);
  const address = /^(?:localhost|127\.0\.0\.1)(?=[:/?#]|$)/iu.test(raw) ? 'http://' + raw : raw;
  try {
    const target = new URL(address, base);
    if (target.hostname === 'localhost') target.hostname = base.hostname;
    const route = target.pathname + target.search + target.hash;
    if (target.origin === base.origin && !target.username && !target.password
      && !target.pathname.startsWith('//') && route.length <= 1024) return target.href;
  } catch { /* The address is incomplete or invalid. */ }
}

function append(history: History, url: string): History {
  const entries = [...history.entries.slice(0, history.index + 1), url].slice(-100);
  return { ...history, entries, index: entries.length - 1 };
}

function observe(history: History, url: string, kind: PreviewNavigationKind): History {
  if (history.entries[history.index] === url) return history;
  if (kind === 'replace') {
    return { ...history, entries: history.entries.map((entry, index) => index === history.index ? url : entry) };
  }
  if (kind === 'pop') {
    const previous = history.index > 0 ? history.entries.lastIndexOf(url, history.index - 1) : -1;
    const next = history.entries.indexOf(url, history.index + 1);
    if (previous >= 0 || next >= 0) {
      return { ...history, index: previous >= 0 && (next < 0 || history.index - previous <= next - history.index) ? previous : next };
    }
  }
  return append(history, url);
}

function load(history: History) {
  return { ...history, frameUrl: history.entries[history.index], revision: history.revision + 1 };
}

export function usePreviewNavigation(server?: string) {
  const [stored, setHistory] = useState(() => start(server));
  const history = stored.server === server ? stored : start(server);
  if (history !== stored) setHistory(history);

  return {
    url: history.entries[history.index],
    frameUrl: history.frameUrl,
    revision: history.revision,
    canBack: history.index > 0,
    canForward: history.index + 1 < history.entries.length,
    open(url: string) {
      setHistory(current => load(url === current.entries[current.index] ? current : append(current, url)));
    },
    move(offset: -1 | 1) {
      setHistory(current => {
        const index = current.index + offset;
        return current.entries[index] ? load({ ...current, index }) : current;
      });
    },
    reload() { setHistory(current => current.server ? load(current) : current); },
    observed(url: string, kind: PreviewNavigationKind, revision: number) {
      setHistory(current => current.server === server && current.revision === revision ? observe(current, url, kind) : current);
    },
  };
}
