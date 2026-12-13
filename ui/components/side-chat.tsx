import { useEffect, useRef } from 'react';
import { ArrowUp, X } from 'lucide-react';
import ReactMarkdown from 'react-markdown';
import { Button } from './arc/button/button';
import { MarkdownReply } from './markdown-reply';
import { linksFromClipboard } from '../message-clipboard';

export type SideAnchor = { id: string; role: string; text: string };
export type SideExchange = { anchor?: SideAnchor; question: string; answer: string };
export type SideThread = { anchor?: SideAnchor; draft: string; exchanges: SideExchange[]; pending?: string; error?: string };
export const emptySideThread: SideThread = { draft: '', exchanges: [] };

function SideQuote({ anchor }: { anchor: SideAnchor }) {
  return <blockquote className="side-anchor"><strong>{anchor.role}</strong>
    <ReactMarkdown skipHtml allowedElements={[]} unwrapDisallowed>{anchor.text}</ReactMarkdown>
  </blockquote>;
}

export function SideChat({ autoFocus = true, thread, onDraft, onAsk, onClose }: {
  autoFocus?: boolean; thread: SideThread; onDraft: (value: string) => void; onAsk: () => void; onClose?: () => void;
}) {
  const transcript = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (transcript.current) transcript.current.scrollTop = transcript.current.scrollHeight;
  }, [thread.exchanges, thread.pending, thread.error]);

  return <section className="code-side-chat" aria-label={onClose ? 'Code side chat' : undefined}>
    {onClose && <header>
      <h2>Side chat</h2>
      <Button variant="ghost" size="sm" aria-label="Close side chat" onClick={onClose}><X size={15}/></Button>
    </header>}
    <div className="side-chat-transcript" ref={transcript} role="log" aria-label="Side chat messages">
      {!thread.exchanges.length && !thread.pending && <p className="changes-meta">Ask about this Code session.</p>}
      {thread.exchanges.map(({ question, answer, anchor }, index) => <div key={index} className="side-chat-exchange">
        {anchor && <SideQuote anchor={anchor} />}
        <div className="side-chat-question"><MarkdownReply text={question} user /></div>
        <MarkdownReply text={answer}/>
      </div>)}
      {thread.pending && <><div className="side-chat-question"><MarkdownReply text={thread.pending} user /></div><p role="status">Thinking…</p></>}
      {thread.error && <p className="activity-error" role="alert">{thread.error}</p>}
    </div>
    <form className="side-chat-form" onSubmit={event => { event.preventDefault(); onAsk(); }}>
      {thread.anchor && <SideQuote anchor={thread.anchor} />}
      <textarea aria-label="Side question" autoFocus={autoFocus} placeholder="Ask a side question…" rows={2}
        maxLength={4000} value={thread.draft} onChange={event => onDraft(event.currentTarget.value)}
        onPaste={event => {
          const text = linksFromClipboard(event.clipboardData);
          if (!text) return;
          event.preventDefault();
          const field = event.currentTarget;
          const { value, selectionStart, selectionEnd } = field;
          const insertion = text.slice(0, Math.max(0, field.maxLength - value.length + selectionEnd - selectionStart));
          onDraft(value.slice(0, selectionStart) + insertion + value.slice(selectionEnd));
          requestAnimationFrame(() => field.setSelectionRange(selectionStart + insertion.length, selectionStart + insertion.length));
        }}
        onKeyDown={event => {
          if (event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing) {
            event.preventDefault();
            onAsk();
          }
        }}/>
      <Button type="submit" size="sm" aria-label="Send side question" disabled={!!thread.pending || !thread.draft.trim()}>
        <ArrowUp size={16}/>
      </Button>
    </form>
  </section>;
}
