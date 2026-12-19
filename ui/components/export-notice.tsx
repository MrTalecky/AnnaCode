import { CircleAlert, CircleCheck, X } from 'lucide-react';
import { useEffect, useEffectEvent, useState } from 'react';
import type { ChatCopy } from '../chat-language';

const messages = {
  en: ['Conversation saved as Markdown', 'Export failed', 'Dismiss'],
  ru: ['Чат сохранён в Markdown', 'Не удалось экспортировать чат', 'Закрыть'],
  uk: ['Чат збережено у форматі Markdown', 'Не вдалося експортувати чат', 'Закрити'],
  es: ['Chat guardado en Markdown', 'No se pudo exportar el chat', 'Cerrar'],
  fr: ['Conversation enregistrée en Markdown', 'Échec de l’exportation', 'Fermer'],
  de: ['Chat als Markdown gespeichert', 'Export fehlgeschlagen', 'Schließen'],
  pt: ['Conversa salva em Markdown', 'Falha ao exportar', 'Fechar'],
  it: ['Chat salvata in Markdown', 'Esportazione non riuscita', 'Chiudi'],
  ja: ['チャットをMarkdown形式で保存しました', 'エクスポートできませんでした', '閉じる'],
  zh: ['聊天已保存为 Markdown 文件', '导出失败', '关闭'],
};

export function ExportNotice({ lang, error, onDismiss }: {
  lang: ChatCopy['lang'];
  error?: string;
  onDismiss: () => void;
}) {
  const [saved, failed, close] = messages[lang];
  const [hovered, setHovered] = useState(false);
  const [focused, setFocused] = useState(false);
  const [closing, setClosing] = useState(false);
  const dismiss = useEffectEvent(onDismiss);
  const success = error === undefined;

  useEffect(() => {
    if (!success || hovered || focused) return;
    let timer: number;
    function schedule() {
      window.clearTimeout(timer);
      if (!document.hidden) {
        timer = window.setTimeout(() => closing ? dismiss() : setClosing(true), closing ? 160 : 4000);
      }
    }
    schedule();
    document.addEventListener('visibilitychange', schedule);
    return () => {
      window.clearTimeout(timer);
      document.removeEventListener('visibilitychange', schedule);
    };
  }, [success, hovered, focused, closing]);

  const Icon = success ? CircleCheck : CircleAlert;
  return <div className="export-notice" data-closing={closing || undefined} data-error={!success || undefined}
    onMouseEnter={() => { setHovered(true); setClosing(false); }} onMouseLeave={() => setHovered(false)}
    onFocus={() => { setFocused(true); setClosing(false); }} onBlur={() => setFocused(false)}>
    <Icon size={16} aria-hidden="true" />
    <span role={success ? 'status' : 'alert'}>{success ? saved : failed}{error && <small>{error}</small>}</span>
    <button type="button" aria-label={close} onClick={onDismiss}><X size={14} aria-hidden="true" /></button>
  </div>;
}
