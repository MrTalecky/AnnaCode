import { traceExtension, type ToolActivity } from '../activity-trace';
import { FolderOpen, GitBranch, X } from 'lucide-react';
import type { Chat, LiveChat } from '../sessions';
import { Button } from './arc/button/button';

export function SessionContext({chat, live, onClose}: {chat: Chat; live: LiveChat; onClose: () => void}) {
  const traces = chat.entries.filter(entry => entry.kind === 'trace');
  const usage = traces.at(-1)?.contextUsage;
  const percent = usage?.limit ? 100 * usage.estimated / usage.limit : undefined;
  const outputs = traces.flatMap(t => t.outputTokens == null ? [] : [t.outputTokens]);
  const calls = new Map<string, number>();
  let total = 0;
  let delegated = 0;
  function count(tool: ToolActivity) {
    const source = traceExtension(tool.name, tool.input);
    const name = source ? tool.name + ' · ' + source.name : tool.name;
    calls.set(name, (calls.get(name) ?? 0) + 1);
    total++;
  }
  for (const trace of traces) for (const step of trace.steps) {
    if (step.kind === 'tool') count(step);
    if (step.kind === 'subagent') for (const child of step.steps) {
      if (child.kind === 'tool') { count(child); delegated++; }
    }
  }
  const path = chat.worktree ?? chat.folder;
  const git = live.diff?.workspace === path ? live.diff : undefined;
  return <aside className="changes-panel agents-panel" aria-label="Session usage">
    <header className="changes-heading"><h2>Session usage</h2>
      <Button variant="ghost" size="sm" aria-label="Close session usage" onClick={onClose}><X size={16}/></Button>
    </header>
    <div className="agent-scroll usage-body">
      <h3>{chat.title}</h3>
      {path && <p title={path}><FolderOpen size={16}/>{path}</p>}
      {git && <p><GitBranch size={16}/>{git.branch || git.base?.slice(0,8)}</p>}
      <section><h4>Context</h4>
        {usage && percent != null ? <>
          <p><strong>{Math.round(percent)}% used</strong><span>≈{usage.estimated.toLocaleString()} / {usage.limit.toLocaleString()}</span></p>
          <meter value={usage.estimated} max={usage.limit} aria-label="Estimated context tokens"/>
          <small>Estimated tokens in the latest request</small>
        </> : <small>No context estimate for this turn</small>}
      </section>
      <section><h4>Session</h4>
        <p>Output tokens <strong>{outputs.length ? outputs.reduce((a,b)=>a+b,0).toLocaleString() : 'Unavailable'}</strong></p>
        {!!outputs.length && outputs.length < traces.length && <small>Reported for {outputs.length} of {traces.length} turns</small>}
        <p>Tool calls <strong>{total}</strong></p>
        {!!delegated && <small>Includes {delegated} calls made by subagents</small>}
        {[...calls].sort((a,b)=>b[1]-a[1]).map(([name,n])=>
          <p key={name}><code>{name}</code><span>{n}</span></p>)}
      </section>
    </div>
  </aside>;
}
