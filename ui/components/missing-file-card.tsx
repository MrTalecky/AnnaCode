import { FileSearch } from 'lucide-react';
import { useState, type ReactNode } from 'react';
import { Button } from './arc/button/button';
import styles from './code-audit-card.module.css';

export function MissingFileCard({ name, count, russian: ru, onSearch, onOpen, journalLink }: {
  name: string;
  count: number;
  russian: boolean;
  onSearch: (name: string) => Promise<string[]>;
  onOpen?: (path: string) => void;
  journalLink: ReactNode;
}) {
  const [results, setResults] = useState<string[]>();
  const [searching, setSearching] = useState(false);
  const [failed, setFailed] = useState(false);
  const title = ru ? 'Файл не найден по указанному пути' : 'File not found at that path';

  async function search() {
    setFailed(false);
    setSearching(true);
    try { setResults(await onSearch(name)); }
    catch { setFailed(true); }
    finally { setSearching(false); }
  }

  return <section className={styles.card} aria-label={title}>
    <div className={styles.header}>
      <span className={styles.mark}><FileSearch size={18} aria-hidden="true" /></span>
      <span className={styles.headline}><strong>{title}</strong>
        <span className={styles.plainSummary}><code>{name}</code></span>
      </span>
    </div>
    <div className={styles.recovery}>
      {!results && <Button variant="secondary" size="sm" loading={searching} disabled={searching} onClick={() => void search()}>
        {ru ? 'Поискать файл в проекте' : 'Find file in project'}
      </Button>}
      <details className={styles.task}>
        <summary>{ru ? 'Почему появилось' : 'Why this appeared'}</summary>
        <p>{ru ? `Попыток чтения без результата: ${count}.` : `Unsuccessful read attempts: ${count}.`}</p>
        {journalLink}
      </details>
      <div role="status">
        {searching && (ru ? 'Ищу по имени…' : 'Searching by name…')}
        {results && (results.length ? (ru ? `Совпадений: ${results.length}` : `Matches: ${results.length}`)
          : (ru ? 'В доступных папках проекта совпадений нет.' : 'No matches in the scanned project folders.'))}
      </div>
      {failed && <div role="alert">{ru ? 'Не удалось выполнить поиск. Проверьте, что папка проекта доступна.' : 'Search failed. Check that the project folder is available.'}</div>}
      {!!results?.length && <ul className={styles.recoveryResults}>{results.map(path => <li key={path}>
        {onOpen ? <Button variant="ghost" size="sm" onClick={() => onOpen(path)}>{path}</Button> : path}
      </li>)}</ul>}
    </div>
  </section>;
}
