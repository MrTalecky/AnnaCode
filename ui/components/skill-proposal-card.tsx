import { ChevronRight } from 'lucide-react';
import { SkillGlyph } from './skill-glyph';
import { useId, useState } from 'react';
import { skillMarkdown, type SkillProposal } from '../chat-cards';
import { Button } from './arc/button/button';
import { CopyAction } from './reply-actions';

export function SkillProposalView({ draft, saved, onSave }: {
  draft: SkillProposal; saved: boolean; onSave?: (draft: SkillProposal) => Promise<void>;
}) {
  const title = useId();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  async function save() {
    if (!onSave || saved || busy) return;
    setBusy(true);
    setError('');
    try { await onSave(draft); }
    catch (reason) { setError(String(reason)); }
    finally { setBusy(false); }
  }
  return <article className="message agent chat-card skill-proposal" aria-labelledby={title}>
    <header><h3 id={title}><SkillGlyph size={17} />{draft.name}</h3><CopyAction label="Copy SKILL.md" getText={() => skillMarkdown(draft)}/></header>
    <p>{draft.description}</p>
    {draft.source_id && <p>Based on <code>{draft.source_id}</code></p>}
    <details><summary><ChevronRight size={14} aria-hidden="true"/>Review SKILL.md</summary><pre>{skillMarkdown(draft)}</pre></details>
    {saved ? <p role="status">Saved to personal skills</p> : onSave &&
      <Button className="skill-save" type="button" disabled={busy} onClick={save}>{busy ? 'Saving…' : draft.target ? 'Save updated skill' : 'Save skill'}</Button>}
    {error && <p role="alert">{error}</p>}
  </article>;
}
