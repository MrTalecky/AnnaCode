import { Grid2X2, List, Search } from 'lucide-react';
import type { ReactNode } from 'react';
import { Button } from '../arc/button/button';

const tabs = [
  ['recents', 'Recents', 'Search recents'],
  ['projects', 'Projects', 'Filter projects by name or path'],
  ['artifacts', 'Artifacts', 'Search artifacts'],
] as const;
export type Collection = typeof tabs[number][0];

export function CollectionHeader({ view, onNavigate, query, onSearch, children }: {
  view: Collection;
  onNavigate: (view: Collection) => void;
  query: string;
  onSearch: (term: string) => void;
  children: ReactNode;
}) {
  return <header className="collection-header">
    <div>
      <h1>Your library</h1>
      <div className="collection-search">
        <Search size={14} aria-hidden="true"/>
        <input type="search" aria-label={tabs.find(([id]) => id === view)?.[2]} placeholder="Search"
          aria-keyshortcuts="Meta+F Control+F" value={query} onChange={event => onSearch(event.currentTarget.value)}/>
        {!query && <span aria-hidden="true"><kbd>{/Mac/.test(navigator.platform) ? '⌘' : 'Ctrl'}</kbd><kbd>F</kbd></span>}
      </div>
    </div>
    <div>
      <nav className="collection-tabs" aria-label="Library">
        {tabs.map(([id, title]) =>
          <button type="button" key={id} aria-current={id === view ? 'page' : undefined}
            onClick={() => onNavigate(id)}>{title}</button>)}
      </nav>
      <div className="collection-actions">{children}</div>
    </div>
  </header>;
}

export function ViewSwitch({ grid, onChange }: { grid: boolean; onChange: (grid: boolean) => void }) {
  return <div className="collection-layout" role="group" aria-label="View">
    <Button size="sm" variant="ghost" aria-label="Show as grid" aria-pressed={grid} onClick={() => onChange(true)}>
      <Grid2X2 size={15} aria-hidden="true"/>
    </Button>
    <Button size="sm" variant="ghost" aria-label="Show as list" aria-pressed={!grid} onClick={() => onChange(false)}>
      <List size={15} aria-hidden="true"/>
    </Button>
  </div>;
}
