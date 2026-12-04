import { ChevronRight } from 'lucide-react';
import { chatActivityAt, folderName, type Chat, type SessionWait } from '../sessions';

const activityTime = new Intl.DateTimeFormat(undefined, {
  month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit',
});

export function CodeWaitingSessions({ sessions, onOpen }: {
  sessions: { chat: Chat; wait: SessionWait }[];
  onOpen: (chat: Chat, questionId?: string) => void;
}) {
  if (!sessions.length) return null;
  return <section className="code-waiting" aria-labelledby="code-waiting-heading">
    <h2 id="code-waiting-heading">Sessions waiting for you</h2>
    <ul>
      {sessions.map(({ chat, wait }) => {
        const at = chatActivityAt(chat);
        return <li key={chat.id}>
          <button type="button" className="code-waiting-item" onClick={() => onOpen(chat, wait.questionId)}>
            <span className="code-waiting-copy">
              <span className="code-waiting-label">
                <strong>{chat.title}</strong>
                <span className="code-waiting-status">{wait.kind === 'approval' ? 'Needs approval' : 'Needs input'}</span>
              </span>
              <span className="code-waiting-detail">{wait.text}</span>
            </span>
            <span className="code-waiting-meta">
              {chat.folder && <span title={chat.folder}>{folderName(chat.folder)}</span>}
              {at > 0 && <time dateTime={new Date(at).toISOString()}>{activityTime.format(at)}</time>}
            </span>
            <ChevronRight size={16} aria-hidden="true" />
          </button>
        </li>;
      })}
    </ul>
  </section>;
}
