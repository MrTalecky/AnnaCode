import { useEffect, useState, type ReactNode } from 'react';
import { listPlugins, type LocalPlugin } from '../desktop';
import type { Chat, ModelSelection } from '../sessions';
import { Archive, Brain, ChartNoAxesColumn, FolderOpen, Plug2, Settings } from 'lucide-react';
import { ComposerModelMenu } from './composer-model-menu';
import { Textarea } from './arc/textarea/textarea';
import { Button } from './arc/button/button';
import { Dialog, DialogContent } from './arc/dialog/dialog';

export function projectUsage(chats: Chat[]) {
  return chats.map(chat => ({
    id: chat.id,
    title: chat.title,
    tokens: chat.entries.reduce((sum, entry) =>
      sum + (entry.kind === 'trace' ? entry.outputTokens ?? 0 : 0), 0),
    artifacts: new Set(chat.entries.flatMap(entry => entry.kind === 'artifact' ? [entry.file.path] : [])).size,
  })).sort((a, b) => b.tokens - a.tokens);
}

export type ProjectSettingsPage = 'general' | 'memory' | 'environment' | 'usage' | 'extensions';

export function ProjectSettings({ open, page, onPage, onClose, onContext, folder, name, chats, files, root, connections, threadModel, onCoordinatorModel, onThreadModel, onModelSettings, onRename, onArchive, instructions, saveInstructions, memory, manualMemory, saveMemory, error: settingsError }: {
  open: boolean;
  page: ProjectSettingsPage;
  onPage: (page: ProjectSettingsPage) => void;
  onClose: () => void;
  onContext: () => void;
  folder: string;
  name: string;
  chats: Chat[];
  files?: number;
  root?: Chat;
  connections: Chat[];
  threadModel?: ModelSelection;
  onCoordinatorModel: (model: ModelSelection) => void;
  onThreadModel: (model: ModelSelection | undefined) => void;
  onModelSettings: () => void;
  onRename: () => void;
  onArchive: () => void;
  instructions?: string;
  manualMemory?: string;
  memory: ReactNode;
  saveInstructions: (value: string) => Promise<boolean>;
  saveMemory: (value: string) => Promise<boolean>;
  error: string;
}) {
  const [goal, setGoal] = useState<string>();
  const [note, setNote] = useState<string>();
  const [saving, setSaving] = useState(false);
  async function save(value: string, operation: (value: string) => Promise<boolean>, clear: () => void) {
    setSaving(true);
    try { if (await operation(value)) clear(); }
    finally { setSaving(false); }
  }
  const [plugins, setPlugins] = useState<LocalPlugin[]>();
  const [error, setError] = useState(false);
  useEffect(() => {
    if (!open || page !== 'extensions') return;
    let active = true;
    setError(false);
    listPlugins().then(items => { if (active) setPlugins(items.filter(item => item.enabled)); })
      .catch(() => { if (active) setError(true); });
    return () => { active = false; };
  }, [open, page]);
  const rows = projectUsage(chats);
  const tokens = rows.reduce((sum, row) => sum + row.tokens, 0);
  return <Dialog open={open} onOpenChange={open => { if (!open) onClose(); }}>
    <DialogContent title="Project settings" description={name} className="project-settings-dialog">
      <div className="project-settings-layout">
        <nav aria-label="Project settings sections">
          {([
            ['general', 'General', Settings], ['memory', 'Memory', Brain], ['environment', 'Environment', FolderOpen],
            ['usage', 'Usage', ChartNoAxesColumn], ['extensions', 'Skills & plugins', Plug2],
          ] as const).map(([item, label, Icon]) =>
            <Button key={item} variant="ghost" aria-pressed={page === item} onClick={() => onPage(item)}>
              <Icon size={15} aria-hidden="true" />{label}
            </Button>)}
        </nav>
        <section key={page} className="workspace-content-in">
          {page === 'general' && <>
            <h2>General</h2>
            <div className="project-settings-row"><span>Name</span><Button variant="secondary" size="sm" onClick={onRename}>{name}</Button></div>
            <form className="project-goal-form" onSubmit={event => {
              event.preventDefault();
              if (goal !== undefined) void save(goal, saveInstructions, () => setGoal(undefined));
            }}>
              <Textarea rows={3} label="What do you want to work on?" value={goal ?? instructions ?? ''} disabled={saving || instructions === undefined}
                onChange={event => setGoal(event.target.value)} maxLength={4096} />
              {goal !== undefined && <Button size="sm" type="submit" disabled={saving}>Save instructions</Button>}
            </form>
            {root && <section className="project-settings-models" aria-label="Models">
              <h3>Models</h3>
              <div className="project-settings-row"><span>Coordinator</span><ComposerModelMenu chat={root} connections={connections} busy={false}
                onSelect={onCoordinatorModel} onSettings={() => { onClose(); onModelSettings(); }} /></div>
              <div className="project-settings-row"><span>Threads</span><ComposerModelMenu chat={threadModel ? { ...root, ...threadModel } : root}
                connections={connections} busy={false} onSelect={onThreadModel} onSettings={() => { onClose(); onModelSettings(); }} /></div>
              {threadModel && <Button variant="ghost" size="sm" onClick={() => onThreadModel(undefined)}>Use coordinator model</Button>}
            </section>}
            <div className="project-settings-row"><span>Archive project</span><Button size="sm" variant="secondary" onClick={onArchive}><Archive size={15} />Archive</Button></div>
          </>}
          {page === 'memory' && <>
            <h2>Memory</h2>
            <form className="project-goal-form" onSubmit={event => {
              event.preventDefault();
              if (note !== undefined) void save(note, saveMemory, () => setNote(undefined));
            }}>
              <Textarea rows={3} label="Manual memory" value={note ?? manualMemory ?? ''} disabled={saving || manualMemory === undefined} onChange={event => setNote(event.target.value)} maxLength={4096} />
              {note !== undefined && <Button size="sm" type="submit" disabled={saving}>Save memory</Button>}
            </form>
            {memory}
          </>}
          {page === 'environment' && <>
            <h2>Environment</h2>
            <dl><dt>Project folder</dt><dd className="project-settings-path">{folder}</dd></dl>
            <Button variant="secondary" onClick={onContext}>Manage project files and folders</Button>
          </>}
          {page === 'usage' && <>
            <h2>Project usage</h2>
            <h3>Activity</h3>
            <dl className="project-usage-metrics">
              <div><dt>Artifacts</dt><dd>{rows.reduce((sum, row) => sum + row.artifacts, 0)}</dd></div>
              <div><dt>Conversations</dt><dd>{rows.length}</dd></div>
              {files !== undefined && <div><dt>Context files</dt><dd>{files}</dd></div>}
            </dl>
            <div className="project-settings-row"><span>Recorded output tokens</span><strong>{tokens.toLocaleString()}</strong></div>
            {tokens > 0 && <div className="project-token-track" aria-hidden="true" />}
            {rows.length > 0 && <table>
              <thead><tr><th>Thread</th><th>Artifacts</th><th>Output tokens</th><th>Share</th></tr></thead>
              <tbody>{rows.map(row => <tr key={row.id}><td>{row.title}</td><td>{row.artifacts}</td>
                <td>{row.tokens.toLocaleString()}</td><td>{tokens ? `${Math.round(row.tokens / tokens * 100)}%` : '—'}</td></tr>)}</tbody>
            </table>}
          </>}
          {settingsError && <p role="alert" className="activity-error">{settingsError}</p>}
          {page === 'extensions' && <>
            <h2>Skills & plugins</h2>
            <p className="subtle">This project inherits your enabled plugins. Use the composer to select skills and connectors available for the current model.</p>
            {error ? <p role="alert">Could not load plugins.</p> : !plugins ? <p role="status">Loading plugins…</p> :
              plugins.length ? <ul className="catalog">{plugins.map(plugin =>
                <li className="catalog-row" key={plugin.folder}><div className="catalog-copy"><strong>{plugin.displayName || plugin.name}</strong>
                  <small>{[...plugin.skills.map(skill => skill.name), ...plugin.servers.filter(server => server.enabled)
                    .map(server => server.label || server.id)].join(', ') || plugin.description}</small></div></li>)}</ul> :
                <p>No enabled plugins.</p>}
          </>}
        </section>
      </div>
    </DialogContent>
  </Dialog>;
}
