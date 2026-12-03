import { useEffect, useRef } from 'react';
import { ArrowUp, X } from 'lucide-react';
import { Button } from './arc/button/button';
import { MarkdownReply } from './markdown-reply';

export type SideAnchor = { id: string; role: string; text: string };
export type SideExchange = { anchor?: SideAnchor; question: string; answer: string };
export type SideThread = { anchor?: SideAnchor; draft: string; exchanges: SideExchange[]; pending?: string; error?: string };
export const emptySideThread: SideThread = { draft: '', exchanges: [] };

export function SideChat({ thread, onDraft, onAsk, onClose }: {
  thread: SideThread; onDraft: (value: string) => void; onAsk: () => void; onClose: () => void;
}) {
  const transcript = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (transcript.current) transcript.current.scrollTop = transcript.current.scrollHeight;
  }, [thread.exchanges, thread.pending, thread.error]);

  return <section className="code-side-chat" aria-label="Code side chat">
    <header>
      <h2>Side chat</h2>
      <Button variant="ghost" size="sm" aria-label="Close side chat" onClick={onClose}><X size={15}/></Button>
    </header>
    <div className="side-chat-transcript" ref={transcript} role="log" aria-label="Side chat messages">
      {!thread.exchanges.length && !thread.pending && <p className="changes-meta">Ask about this Code session.</p>}
      {thread.exchanges.map(({ question, answer, anchor }, index) => <div key={index} className="side-chat-exchange">
        {anchor && <blockquote className="side-anchor"><strong>{anchor.role}</strong>{anchor.text}</blockquote>}
        <p className="side-chat-question">{question}</p>
        <MarkdownReply text={answer}/>
      </div>)}
      {thread.pending && <><p className="side-chat-question">{thread.pending}</p><p role="status">Thinking…</p></>}
      {thread.error && <p className="activity-error" role="alert">{thread.error}</p>}
    </div>
    <form className="side-chat-form" onSubmit={event => { event.preventDefault(); onAsk(); }}>
      {thread.anchor && <blockquote className="side-anchor"><strong>{thread.anchor.role}</strong>{thread.anchor.text}</blockquote>}
      <textarea aria-label="Side question" autoFocus placeholder="Ask a side question…" rows={2}
        maxLength={4000} value={thread.draft} onChange={event => onDraft(event.currentTarget.value)}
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
