import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from 'react';
import { createPortal } from 'react-dom';
import { MessageCirclePlus, Mic, Reply, Square, X } from 'lucide-react';
import type { DictationOptions } from '../desktop';
import type { MessageReply } from '../message-replies';
import { useVoiceDictation } from './voice-dictation';
import './selection-replies.css';

type Anchor = { range: Range; reply: MessageReply };
type Draft = Anchor & { index?: number };
type Position = { top: number; left: number; below: boolean };

function selectionIn(root: HTMLElement): Anchor | undefined {
  const selection = window.getSelection();
  if (!selection || selection.rangeCount !== 1 || selection.isCollapsed) return;
  const range = selection.getRangeAt(0).cloneRange();
  const element = range.commonAncestorContainer;
  const body = (element instanceof Element ? element : element.parentElement)?.closest('.assistant-markdown');
  const message = body?.closest<HTMLElement>('article[data-message-id]');
  if (!message?.dataset.messageId || !root.contains(message) || !body || body.hasAttribute('data-streaming')) return;
  const quote = selection.toString().trim();
  if (!quote || range.cloneContents().querySelector('button,textarea,input')) return;
  return { range, reply: { source: message.dataset.messageId, role: message.classList.contains('user') ? 'user' : 'agent', quote, note: '' } };
}

function ReplyEditor({ draft, ru, dictation, close }: {
  draft: Draft; ru: boolean; dictation: DictationOptions & { scope: string }; close: (reply?: MessageReply, focus?: boolean) => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLTextAreaElement>(null);
  const [position, setPosition] = useState<Position>();
  const [note, setNote] = useState(draft.reply.note);
  const voice = useVoiceDictation(dictation, text => setNote(n => [n, text].filter(Boolean).join(' ')));
  const recording = voice.phase !== 'idle';
  const save = () => close({ ...draft.reply, note: note.trim() }, true);
  const exit = useRef(() => {});
  exit.current = () => close(note.trim() && note.trim() !== draft.reply.note ? { ...draft.reply, note: note.trim() } : undefined);
  useLayoutEffect(() => {
    const node = box.current!;
    const { range } = draft;
    function place() {
      const area = range.getBoundingClientRect();
      if (!area.height || area.bottom < 0 || area.top > innerHeight) { exit.current(); return; }
      const below = area.top < node.offsetHeight + 16;
      const left = Math.max(8, Math.min(innerWidth - node.offsetWidth - 8, area.left + (area.width - node.offsetWidth) / 2));
      const top = Math.max(8, Math.min(innerHeight - node.offsetHeight - 8, below ? area.bottom + 8 : area.top - node.offsetHeight - 8));
      setPosition({ left, top, below });
    }
    const observer = new ResizeObserver(place);
    observer.observe(node);
    place();
    input.current?.focus({ preventScroll: true });
    const highlight = draft.index === undefined && typeof Highlight !== 'undefined' && CSS.highlights;
    if (highlight) highlight.set('reply-selection', new Highlight(range));
    function outside(e: PointerEvent) { if (!node.contains(e.target as Node)) exit.current(); }
    document.addEventListener('pointerdown', outside, true);
    window.addEventListener('resize', place);
    window.addEventListener('scroll', place, true);
    return () => {
      if (highlight) highlight.delete('reply-selection');
      observer.disconnect();
      document.removeEventListener('pointerdown', outside, true);
      window.removeEventListener('resize', place);
      window.removeEventListener('scroll', place, true);
    };
  }, [draft]);
  const placeholder = ru ? 'Ответить AnnaCode' : 'Reply to AnnaCode';
  const action = draft.index !== undefined ? (ru ? 'Сохранить ответ' : 'Save reply') : (ru ? 'Добавить к сообщению' : 'Add to message');
  return createPortal(<div role="dialog" aria-label={placeholder} className="selection-reply" ref={box}
    style={{top:position?.top,left:position?.left,visibility:position?'visible':'hidden'}} data-below={position?.below}
    onKeyDown={e => {
      e.stopPropagation();
      if (e.nativeEvent.isComposing) return;
      if (e.key === 'Escape') { e.preventDefault(); close(); }
      if (e.target === input.current && e.key === 'Enter' && !e.shiftKey) {
        e.preventDefault();
        if (!recording) save();
      }
    }}>
    <blockquote>{draft.reply.quote}</blockquote>
    <div>
      <textarea ref={input} rows={1} placeholder={placeholder} aria-label={placeholder} value={note + voice.preview}
        readOnly={recording} onChange={event => setNote(event.target.value)}
        onCopy={e => {
          if (e.currentTarget.selectionStart === e.currentTarget.selectionEnd) {
            e.preventDefault();
            e.clipboardData.setData('text/plain', draft.reply.quote);
          }
        }}/>
      <button type="button" aria-label={recording ? (ru?'Остановить запись':'Stop dictation') : (ru?'Продиктовать ответ':'Dictate reply')}
        onClick={() => voice.phase === 'listening' ? void voice.finish() : recording ? voice.cancel() : void voice.start()}>
        {recording ? <Square/> : <Mic/>}
      </button>
      <button type="button" title={action} aria-label={action} disabled={recording} onClick={save}><MessageCirclePlus/></button>
    </div>
    {voice.error && <small role="alert">{voice.error}</small>}
  </div>, document.body);
}

export function SelectionReplies({ transcript, editor, ru, dictation, replies = [], change, disabled }: {
  transcript: RefObject<HTMLDivElement | null>; editor: RefObject<HTMLTextAreaElement | null>;
  dictation: DictationOptions & { scope: string }; ru: boolean; replies?: MessageReply[]; change: (next: MessageReply[]) => void; disabled: boolean;
}) {
  const [draft, setDraft] = useState<Draft>();
  useEffect(() => {
    if (disabled) { setDraft(undefined); return; }
    const root = transcript.current;
    if (!root) return;
    function select(e: MouseEvent | KeyboardEvent) {
      if (e instanceof MouseEvent ? e.button !== 0 : e.key !== 'Shift') return;
      const anchor = selectionIn(root!);
      if (anchor) setDraft(anchor);
    }
    root.addEventListener('mouseup', select);
    root.addEventListener('keyup', select);
    return () => {
      root.removeEventListener('mouseup', select);
      root.removeEventListener('keyup', select);
    };
  }, [transcript, disabled]);
  return <>
    {!!replies.length && <div className="message-replies">
      {replies.map((reply, index) => <div key={index}>
        <button type="button" aria-label={ru?'Изменить ответ':'Edit reply'} title={[reply.quote,reply.note].filter(Boolean).join('\n')}
          disabled={disabled} onClick={event => {
            const range = new Range();
            range.selectNodeContents(event.currentTarget);
            setDraft({range,reply,index});
          }}>
          <Reply/><span>“{reply.quote}”</span>{reply.note && <small>{ru?'С ответом':'With reply'}</small>}
        </button>
        <button type="button" aria-label={ru?'Убрать цитату':'Remove quote'} onClick={() => change(replies.filter((_, i) => index !== i))}><X/></button>
      </div>)}
    </div>}
    {draft && <ReplyEditor draft={draft} ru={ru} dictation={dictation} close={(reply, focus) => {
      if (reply) {
        const next = replies.slice();
        next[draft.index ?? replies.length] = reply;
        change(next);
      }
      window.getSelection()?.removeAllRanges();
      setDraft(undefined);
      if (focus) editor.current?.focus({preventScroll:true});
    }}/>}
  </>;
}
