import { Check, CircleAlert, Copy, MessageSquare, RotateCw } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { Button } from './arc/button/button';

import { copyText } from '../desktop';
import { messageClipboardHtml } from '../message-clipboard';

export function CopyAction({ label, getText, richMessage }: { label: string; getText: () => string; richMessage?: boolean }) {
  const [feedback, setFeedback] = useState<{ status: 'copied' | 'failed'; pointer: boolean }>();
  const timer = useRef<number | undefined>(undefined);
  const latest = useRef(0);
  useEffect(() => () => {
    latest.current++;
    window.clearTimeout(timer.current);
  }, []);
  const message = feedback?.status === 'copied' ? 'Copied' : feedback?.status === 'failed' ? 'Could not copy' : '';
  return <>
    <Button size="sm" variant="ghost" type="button" title={message || label} aria-label={label} onClick={async event => {
      const request = ++latest.current;
      const pointer = event.detail > 0;
      window.clearTimeout(timer.current);
      let status: 'copied' | 'failed';
      try {
        await copyText(getText(), richMessage ? messageClipboardHtml(event.currentTarget) : undefined);
        status = 'copied';
      } catch {
        status = 'failed';
      }
      if (request !== latest.current) return;
      setFeedback({ status, pointer });
      timer.current = window.setTimeout(() => setFeedback(undefined), 1800);
    }}>
      <span className="reply-copy-glyph" aria-hidden="true" data-feedback={feedback?.status} data-pointer={feedback?.pointer || undefined}>
        <Copy size={14} data-glyph="idle" />
        <Check size={14} data-glyph="copied" />
        <CircleAlert size={14} data-glyph="failed" />
      </span>
    </Button>
    <span className="reply-action-status" role="status">{message}</span>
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
