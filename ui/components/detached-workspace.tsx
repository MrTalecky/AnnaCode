import { Channel, invoke } from '@tauri-apps/api/core';
import { useEffect, useState } from 'react';
import { ChangesPanel, type ProjectPane } from './changes-panel';
import { Button } from './arc/button/button';
import { worktreeDiff, type WorktreeDiff } from '../desktop';
import { ready } from '../sessions';
import { documentDraftKey, storeDocumentDraft, type DocumentDraft } from '../document-drafts';

export type DockSession = {
  sessionId: string; project: string; workspace: string; title: string;
  panes: ProjectPane[]; review: string; file: string; archived: boolean; draft?: DocumentDraft;
};

export function openWorkspaceWindow(session: DockSession, onClose: () => void) {
  const closed = new Channel<null>();
  closed.onmessage = onClose;
  return invoke<void>('detach_workspace', { session, closed });
}

export function returnWorkspaceWindow() {
  return invoke<void>('dock_workspace');
}

export function DetachedWorkspace() {
  const [session, setSession] = useState<DockSession>();
  const [error, setError] = useState('');
  const [diff, setDiff] = useState<WorktreeDiff | null>(null);
  const [diffError, setDiffError] = useState('');
  const [revision, refresh] = useState(0);

  useEffect(() => {
    let current = true;
    void invoke<DockSession>('detached_workspace').then(value => {
      if (!current) return;
      if (value.draft && value.file) {
        storeDocumentDraft(documentDraftKey(value.sessionId, value.workspace, value.file), value.draft);
      }
      setSession(value);
    }).catch(reason => { if (current) setError(String(reason)); });
    return () => { current = false; };
  }, []);

  useEffect(() => {
    if (!session?.panes.includes('git')) return;
    let current = true;
    void worktreeDiff(session.sessionId).then(value => {
      if (current) { setDiffError(''); setDiff(value); }
    }).catch(reason => { if (current) setDiffError(String(reason)); });
    return () => { current = false; };
  }, [session, revision]);

  const restore = () => { void returnWorkspaceWindow().catch(reason => setError(String(reason))); };
  return <main className="detached-workspace" aria-label="Detached workspace">
    {error && <p className="activity-error" role="alert">{error}</p>}
    {session ? <div className="changes-panel workspace-dock">
      <ChangesPanel panes={session.panes} project={session.project} workspace={session.workspace}
        consoleAvailable={!session.archived} sessionId={session.sessionId} selection={session.review} choices={[]}
        state={{ ...ready, diff, diffError }} initialFile={session.file} onSelect={() => {}}
        onClose={restore} onDock={restore} onRefresh={() => refresh(value => value + 1)}/>
    </div> : <><p className="changes-meta" role="status">Opening workspace…</p>
      <Button variant="ghost" size="sm" onClick={restore}>Return to main window</Button></>}
  </main>;
}
