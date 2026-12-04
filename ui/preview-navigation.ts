import { useState } from 'react';

export type PreviewNavigationKind = 'push' | 'replace' | 'pop';

type History = {
  entries: string[];
  index: number;
  frameUrl: string;
  revision: number;
};

type Tab = { id: string; history: History };
type TabState = { server?: string; activeId?: string; tabs: Tab[] };

function newTab(id: string, url: string): Tab {
  return { id, history: { entries: [url], index: 0, frameUrl: url, revision: 0 } };
}

function start(server?: string): TabState {
  return server ? { server, activeId: 'initial', tabs: [newTab('initial', server)] } : { tabs: [] };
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
  const [stored, setState] = useState(() => start(server));
  const state = stored.server === server ? stored : start(server);
  if (state !== stored) setState(state);
  const history = state.tabs.find(tab => tab.id === state.activeId)?.history;

  function update(id: string | undefined, change: (history: History) => History) {
    setState(current => {
      if (current.server !== server) return current;
      const tab = current.tabs.find(tab => tab.id === id);
      if (!tab) return current;
      const history = change(tab.history);
      if (history === tab.history) return current;
      return { ...current, tabs: current.tabs.map(item => item === tab ? { ...tab, history } : item) };
    });
  }

  return {
    activeId: state.activeId,
    tabs: state.tabs.map(({ id, history }) => ({ id, url: history.entries[history.index], frameUrl: history.frameUrl, revision: history.revision })),
    url: history?.entries[history.index],
    revision: history?.revision ?? 0,
    canBack: !!history && history.index > 0,
    canForward: !!history && history.index + 1 < history.entries.length,
    add() {
      if (!server) return;
      const id = crypto.randomUUID();
      setState(current => current.server === server
        ? { ...current, activeId: id, tabs: [...current.tabs, newTab(id, server)] } : current);
    },
    select(id: string) {
      setState(current => current.activeId !== id && current.tabs.some(tab => tab.id === id)
        ? { ...current, activeId: id } : current);
    },
    close(id: string) {
      setState(current => {
        const index = current.tabs.findIndex(tab => tab.id === id);
        if (index < 0 || current.tabs.length === 1) return current;
        const tabs = current.tabs.filter(tab => tab.id !== id);
        const activeId = current.activeId === id ? tabs[Math.min(index, tabs.length - 1)].id : current.activeId;
        return { ...current, activeId, tabs };
      });
    },
    open(url: string) {
      update(state.activeId, current => load(url === current.entries[current.index] ? current : append(current, url)));
    },
    move(offset: -1 | 1) {
      update(state.activeId, current => {
        const index = current.index + offset;
        return current.entries[index] ? load({ ...current, index }) : current;
      });
    },
    reload() { update(state.activeId, load); },
    reloadAll() {
      setState(current => current.tabs.length > 0
        ? { ...current, tabs: current.tabs.map(tab => ({ ...tab, history: load(tab.history) })) } : current);
    },
    observed(id: string, url: string, kind: PreviewNavigationKind, revision: number) {
      update(id, current => current.revision === revision ? observe(current, url, kind) : current);
    },
  };
}
