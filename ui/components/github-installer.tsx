import { useEffect, useRef, useState } from 'react';
import { Star, ChevronRight } from 'lucide-react';
import { githubSearch, githubCatalog, githubReview, githubInstall, type GitHubSource, type GitHubReview, type GitHubResult, type LocalPlugin } from '../desktop';
import { Dialog, DialogContent } from './arc/dialog/dialog';
import { Button } from './arc/button/button';
import { Input } from './arc/input/input';
import { MessageLink } from './markdown-reply';
import { Alert } from './arc/alert/alert';
import { ConnectorGlyph } from './connector-glyph';

function repository(value: string) {
  const link = /^https:\/\/github\.com\/\S+$/i.test(value) ? value.split(/[?#]/, 1)[0] : value;
  const match = link.match(/^(?:https:\/\/github\.com\/)?([\w.-]+\/[\w.-]+?)(?:\.git)?(?:\/(?:tree|blob)\/([\w.-]+)(?:\/([^\s?#]+?))?)?\/?$/i);
  if (!match) return;
  try {
    return { repo: match[1], revision: match[2] || 'HEAD', path: decodeURIComponent(match[3] || '') };
  } catch { return; }
}

// Only direct user requests. Prose, shell commands and arbitrary URLs stay in the conversation.
export function requestedGitHub(text: string) {
  const match = text.trim().match(/^(?:установи|подключи|добавь|поставь|install|add|connect)\s+([^\r\n]+)$/iu);
  if (!match) return;
  const value = match[1].replace(/[.!]$/, '').replace(/^(?:globally|глобально)\s+|\s+(?:globally|глобально)$/giu, '');
  const name = value.replace(/^(?:плагин|скилл?|plugin|skill|mcp(?:[ -](?:сервер|server))?)\s+/iu, '')
    .replace(/^(?:из|с|from)\s+(?:github|гитхаба)\s+|\s+(?:из|с|from)\s+(?:github|гитхаба)$/giu, '');
  if (repository(name)) {
    if (name !== value || /^https:\/\/github\.com\//i.test(name)) return name;
    // Bare paths in a coding task are often files. Only a clear install intent can use the shorthand.
    if (!/^(?:install|установи|поставь)\s/iu.test(text.trim()) || /^(?:src|lib|test|tests|docs|ui|app|dist|build|public|assets|\.+)\//i.test(name)
      || /\.[a-z0-9]{1,10}$/i.test(name.replace(/\.git$/i, ''))) return;
    return name;
  }
  if (name !== value && /^[\p{L}\d][\p{L}\d._-]*(?: [\p{L}\d._-]+){0,3}$/u.test(name)) {
    return name + (/^mcp/i.test(value) ? ' mcp' : /^(?:скилл?|skill)\s/iu.test(value) ? ' skill' : '');
  }
}

function russianError(message: string) {
  if (/limited/.test(message)) return 'Лимит запросов исчерпан. Попробуйте позже.';
  if (/not found/.test(message)) return 'Не удалось найти публичный репозиторий, ревизию или пакет.';
  if (/manual setup/.test(message)) return 'Сервер требует дополнительных настроек. Импортируйте готовый файл MCP через Plugins → Add.';
  if (/metadata do not match|repository does not match/.test(message)) return 'Данные издателя или репозитория не совпадают. Установка остановлена.';
  if (/list tools|list MCP tools|returned no tools/.test(message)) return 'Не удалось получить инструменты. Проверьте доступ к серверу, а для локального пакета — наличие Node.js.';
  if (/changed/.test(message)) return 'Пакет изменился. Откройте его ещё раз и проверьте версию.';
  if (/timed out|interrupted|reach the registry/.test(message)) return 'Не удалось завершить запрос. Проверьте соединение и повторите попытку.';
  if (/Invalid repository|short search term/.test(message)) return 'Введите название, owner/repository или полную ссылку на GitHub.';
  return 'Не удалось обработать пакет. ' + message;
}

type Props = {
  initial?: string; ru?: boolean;
  onClose: () => void;
  onInstalled: (plugin: LocalPlugin, source: GitHubSource) => void;
};
type Catalog = { repo: string; sha: string; paths: string[] };
type Selection = { source: GitHubSource; review: GitHubReview };

export function GitHubInstaller({ initial = '', ru = false, onClose, onInstalled }: Props) {
  const [query, setQuery] = useState(initial);
  const [results, setResults] = useState<GitHubResult[]>();
  const [filter, setFilter] = useState('');
  const [catalog, setCatalog] = useState<Catalog>();
  const [selection, setSelection] = useState<Selection>();
  const [status, setStatus] = useState<'reading' | 'installing'>();
  const [error, setError] = useState('');
  const busy = useRef(false);
  const started = useRef(false);
  const t = (en: string, russian: string) => ru ? russian : en;
  async function run(fn: () => Promise<void>, installing = false) {
    if (busy.current) return;
    busy.current = true;
    setStatus(installing ? 'installing' : 'reading');
    setError('');
    try { await fn(); }
    catch (e) { setError(ru ? russianError(String(e)) : String(e)); }
    finally { busy.current = false; setStatus(undefined); }
  }
  async function choose({ repo, sha }: Catalog, path: string) {
    const source = { repo, sha, path };
    setSelection({ source, review: await githubReview(source) });
  }
  async function lookup(value: string) {
    setFilter('');
    setCatalog(undefined);
    setSelection(undefined);
    const parsed = repository(value.trim());
    if (!parsed) {
      setResults(undefined);
      const found = await githubSearch(value.trim());
      setResults(found);
      return;
    }
    const { repo, revision, path } = parsed;
    const data = await githubCatalog(repo, revision);
    const paths = data.paths.filter(p => !path || p === path || p.startsWith(path + '/'));
    const next = { repo, sha: data.sha, paths };
    setCatalog(next);
    if (paths.length === 1) await choose(next, paths[0]);
  }
  useEffect(() => {
    if (!initial || started.current) return;
    started.current = true;
    void run(() => lookup(initial));
  }, [initial]);

  const paths = catalog?.paths.filter(path => path.toLowerCase().includes(filter.trim().toLowerCase())) ?? [];
  const review = selection?.review;
  const local = review?.target?.startsWith('npx ');
  const title = t('Install from GitHub', 'Установка из GitHub');
  const installing = status === 'installing';
  const back = () => {
    if (selection && (catalog?.paths.length ?? 0) > 1) setSelection(undefined);
    else { setSelection(undefined); setCatalog(undefined); }
    setError('');
  };
  return <Dialog open onOpenChange={open => { if (!open && !installing) onClose(); }}>
    <DialogContent title={title} description={t('Public repositories · All AnnaCode projects', 'Публичные репозитории · Все проекты AnnaCode')}>
      <div className="service-form github-installer">
        {!catalog && <form onSubmit={e => { e.preventDefault(); void run(() => lookup(query)); }}>
          <Input label={t('Name or GitHub link', 'Название или ссылка на GitHub')} placeholder="owner/repository"
            required maxLength={600} value={query} onChange={e => { setQuery(e.target.value); setResults(undefined); setError(''); }} disabled={!!status}/>
          <Button type="submit" disabled={!!status || !query.trim()}>{t('Find', 'Найти')}</Button>
        </form>}
        {catalog && <div className="service-endpoint">
          <ConnectorGlyph label="GitHub" size={18}/>
          <MessageLink href={'https://github.com/' + catalog.repo + (selection ? '/blob/' + catalog.sha + '/' + selection.source.path.split('/').map(encodeURIComponent).join('/') : '/tree/' + catalog.sha)}>
            {catalog.repo} · {catalog.sha.slice(0, 8)} ↗
          </MessageLink>
        </div>}
        {selection && review ? <>
          <div className="package-review">
            <strong>{review.title}</strong>
            <small>{selection.source.path}{!!review.files && ' · ' + t('Files', 'Файлов') + ' ' + review.files}</small>
            {review.target && <code>{review.target}</code>}
          </div>
          <small>{review.kind === 'server'
            ? local ? t('This downloads and runs third-party code on this Mac to list MCP tools. Only continue if you trust the publisher.', 'Для проверки инструментов MCP на этом Mac скачается и запустится сторонний код. Продолжайте, только если доверяете издателю.')
              : t('AnnaCode will request the tool list from this server and enable it if successful.', 'AnnaCode запросит список инструментов у этого сервера и включит его после успешной проверки.')
            : review.kind === 'skill' ? t('Review the instructions at the link before enabling this skill.', 'Проверьте инструкции по ссылке перед включением навыка.')
              : t('Installed disabled. Review instructions and server permissions in Plugins before enabling.', 'Пакет установится выключенным. Проверьте инструкции и разрешения серверов в Plugins перед включением.')}</small>
        </> : catalog ? <>
          <small>{catalog.paths.length ? t('Choose a manifest', 'Выберите расширение') : t('No supported manifest here. Look for SKILL.md, .claude-plugin/plugin.json, server.json or .mcp.json.', 'Не найдено расширений. Нужен SKILL.md, .claude-plugin/plugin.json, server.json или .mcp.json.')}</small>
          {catalog.paths.length > 8 && <Input label={t('Filter packages', 'Фильтр по пути')} value={filter} onChange={e => setFilter(e.target.value)}/>}
          {!!catalog.paths.length && !paths.length && <small>{t('No matching paths', 'Нет совпадений')}</small>}
          <div className="github-options">{paths.map(path => <button type="button" key={path} disabled={!!status}
            onClick={() => void run(() => choose(catalog, path))}><span>{path}</span><ChevronRight size={15}/></button>)}</div>
        </> : results && <>
          <small>{results.length ? t('Sorted by stars. Verify the publisher before installing.', 'По числу звёзд. Проверьте издателя перед установкой.') : t('No matches. Try a repository link.', 'Совпадений нет. Укажите ссылку на репозиторий.')}</small>
          <div className="github-options">{results.map(item => <button type="button" key={item.repo} disabled={!!status}
            onClick={() => void run(() => lookup(item.repo))}>
            <span><strong>{item.repo}</strong><small>{item.description}</small></span>
            <span><Star size={14}/> {item.stars.toLocaleString()}</span>
          </button>)}</div>
        </>}
        {status && <small role="status">{installing ? t('Installing…', 'Устанавливаю…') : t('Checking GitHub…', 'Проверяю GitHub…')}</small>}
        {error && <Alert tone="danger" title={error}/>}
        <div className="provider-actions">
          {catalog && <Button type="button" variant="ghost" disabled={!!status} onClick={back}>{t('Back', 'Назад')}</Button>}
          <Button type="button" variant="secondary" disabled={installing} onClick={onClose}>{t('Cancel', 'Отмена')}</Button>
          {selection && <Button type="button" disabled={!!status} loading={installing} onClick={() => void run(async () => {
            onInstalled(await githubInstall(selection.source, selection.review.hash), selection.source);
          }, true)}>{review?.kind === 'server' ? local ? t('Run and connect', 'Запустить и подключить') : t('Connect', 'Подключить')
            : review?.kind === 'skill' ? t('Install and enable', 'Установить и включить') : t('Install', 'Установить')}</Button>}
        </div>
      </div>
    </DialogContent>
  </Dialog>;
}
