import { Check, Copy, MessageSquare, RotateCw } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { Button } from './arc/button/button';

import { copyText } from '../desktop';
import { messageClipboardHtml } from '../message-clipboard';

export function CopyAction({ label, getText, richMessage }: { label: string; getText: () => string; richMessage?: boolean }) {
  const [status, setStatus] = useState<'copied' | 'failed'>();
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  return <>
    <Button size="sm" variant="ghost" type="button" title={status === 'copied' ? 'Copied' : label} aria-label={label} onClick={async event => {
      window.clearTimeout(timer.current);
      try { await copyText(getText(), richMessage ? messageClipboardHtml(event.currentTarget) : undefined); setStatus('copied'); }
      catch { setStatus('failed'); }
      timer.current = window.setTimeout(() => setStatus(undefined), 1800);
    }}>
      {status === 'copied' ? <Check size={14} aria-hidden="true" /> : <Copy size={14} aria-hidden="true" />}
    </Button>
    {status && <span className="reply-action-status" role="status">{status === 'copied' ? 'Copied' : 'Could not copy'}</span>}
  </>;
}

export function SideQuestionAction({ onClick }: { onClick: () => void }) {
  return <Button size="sm" variant="ghost" type="button" title="Ask in side chat" aria-label="Ask in side chat" onClick={onClick}><MessageSquare size={14}/></Button>;
}

export function ReplyActions({ text, onSideQuestion, onRepeat }: { text: string; onSideQuestion?: () => void; onRepeat?: () => void }) {
  return <div className="reply-actions" role="group" aria-label="Response actions">
    <CopyAction label="Copy response" getText={() => text} richMessage />
    {onSideQuestion && <SideQuestionAction onClick={onSideQuestion}/>}
    {onRepeat && <Button size="sm" variant="ghost" type="button" title="Repeat as a new request" aria-label="Repeat request" onClick={onRepeat}>
      <RotateCw size={14} aria-hidden="true" />
    </Button>}
  </div>;
}
