import { memo, useRef, useState, type ReactNode } from 'react';
import ReactMarkdown, { defaultUrlTransform, type Components } from 'react-markdown';
import remarkGfm from 'remark-gfm';
import { openArtifact, openMessageLink, type Artifact } from '../desktop';
import { HighlightedCode } from './highlighted-code';
import { CopyAction } from './reply-actions';
import { historyAnchor, type HistoryAnchor } from '../chat-history';
import type { ArtifactDelivery } from '../sessions';
import { webLink } from '../message-clipboard';

export function MessageLink({ href, children, onHistoryLink, artifact, showReference, onProjectLink }: {
  href?: string; children?: ReactNode; onHistoryLink?: (anchor: HistoryAnchor) => boolean; artifact?: Artifact; showReference?: boolean;
  onProjectLink?: (path: string) => void;
}) {
  const [error, setError] = useState('');
  const anchor = historyAnchor(href);
  if (anchor && onHistoryLink) return <>
    <a href={href} onClick={event => {
      event.preventDefault();
      setError(onHistoryLink(anchor) ? '' : 'The original message is unavailable.');
    }}>{children}</a>
    {error && <span className="message-link-error" role="status"> {error}</span>}
  </>;
  const projectPath = !artifact && onProjectLink ? projectFilePath(href) : undefined;
  if (projectPath && onProjectLink) return <a className="message-project-link" href={href} title={projectPath}
    onClick={event => { event.preventDefault(); onProjectLink(projectPath); }}>{children}</a>;
  if (!href || (!artifact && !webLink(href))) return showReference && href && !/^(?:[\w+.-]+:|\/\/)/u.test(href)
    ? <span className="message-file-reference" title={href}>{children}</span> : <span>{children}</span>;
  return <><a href={href} target="_blank" rel="noopener noreferrer" onClick={event => {
    event.preventDefault();
    setError('');
    const opening = artifact ? openArtifact(artifact) : openMessageLink(href);
    opening.catch(problem => setError(String(problem)));
  }}>{children}</a>{error && <span className="message-link-error" role="status"> {error}</span>}</>;
}

function MarkdownTable({ children }: { children?: ReactNode }) {
  const table = useRef<HTMLTableElement>(null);
  return <div className="markdown-table">
    <div className="markdown-table-scroll" tabIndex={0} role="region" aria-label="Response table">
      <table ref={table}>{children}</table>
    </div>
    <div className="table-actions">
      <CopyAction label="Copy table" getText={() => Array.from(table.current?.rows ?? [], row =>
        Array.from(row.cells, cell => (cell.textContent ?? '').replace(/\s+/gu, ' ').trim()).join('\t')).join('\n')} />
    </div>
  </div>;
}

const components: Components = {
  a: MessageLink,
  table: MarkdownTable,
  pre: ({ node, children }) => {
    const code = node?.children[0];
    if (code?.type !== 'element' || code.tagName !== 'code' || !code.children.every(child => child.type === 'text')) return <pre>{children}</pre>;
    const language = String(code.properties.className ?? '').match(/language-([\w+-]+)/)?.[1];
    return <HighlightedCode text={code.children.map(child => child.value).join('').replace(/\n$/, '')} title={language || 'Code'} language={language}/>;
  },
  tr: ({ children, node }) => {
    const cells = node?.children.filter(child => child.type === 'element') ?? [];
    const emphasized = cells.length > 0 && cells.every(cell => {
      const content = cell.children.filter(child => child.type !== 'text' || child.value.trim());
      return cell.tagName === 'td' && content.length === 1 && content[0].type === 'element' && content[0].tagName === 'strong';
    });
    return <tr data-emphasis={emphasized || undefined}>{children}</tr>;
  },
  th: ({ children, align, style }) => <th scope="col" style={{ ...style, textAlign: align === 'char' ? style?.textAlign : align ?? style?.textAlign }}>{children}</th>,
};
const plugins = [remarkGfm];

function artifactPath(href?: string) {
  const relative = href?.replace(/^\.\//u, '').match(/^\.agent-harness\/artifacts\/([^?#]+)$/u)?.[1];
  if (!relative) return;
  try {
    const parts = relative.split('/').map(decodeURIComponent);
    if (parts.some(part => !part || part === '.' || part === '..' || /[\/\\\u0000-\u001f]/u.test(part))) return;
    return parts.join('/');
  } catch {
    return;
  }
}

function projectFilePath(href?: string) {
  if (!href || /^(?:[\w+.-]+:|\/)/u.test(href)) return;
  const path = href.split(/[?#]/u, 1)[0]?.replace(/^\.\//u, '');
  if (!path) return;
  try {
    const parts = path.split('/').map(decodeURIComponent);
    if (parts.some(part => !part || part.startsWith('.') || /[/:\\\u0000-\u001f]/u.test(part))) return;
    return parts.join('/');
  } catch {
    return;
  }
}

export const MarkdownReply = memo(function MarkdownReply({ text, onHistoryLink, artifactDelivery, artifactCards, onProjectLink, user = false }: {
  text: string; onHistoryLink?: (anchor: HistoryAnchor) => boolean;
  artifactDelivery?: ArtifactDelivery; artifactCards?: Artifact[]; user?: boolean; onProjectLink?: (path: string) => void;
}) {
  function resolveArtifact(href?: string) {
    if (!artifactDelivery) return;
    const path = artifactPath(href);
    if (!path) return;
    const card = artifactCards?.find(file => file.path === path && file.project === artifactDelivery.project);
    return { file: card ?? { project: artifactDelivery.project, path }, duplicate: !!card && !artifactDelivery.keepLinks };
  }

  return <div className={user ? 'assistant-markdown user-markdown' : 'assistant-markdown'}>
    <ReactMarkdown remarkPlugins={plugins}
      components={{
        ...components,
        img: ({ alt }) => <span>{alt}</span>,
        a: ({ href, children }) => {
          const artifact = resolveArtifact(href);
          if (artifact?.duplicate) return <>{children}</>;
          return <MessageLink href={href} onHistoryLink={onHistoryLink} artifact={artifact?.file} showReference={user} onProjectLink={onProjectLink}>{children}</MessageLink>;
        },
        p: ({ node, children }) => {
          const content = node?.children.filter(child => child.type !== 'text' || child.value.trim());
          if (content?.length && content.every(child => child.type === 'element' && child.tagName === 'a'
            && typeof child.properties.href === 'string' && resolveArtifact(child.properties.href)?.duplicate)) return null;
          return <p>{children}</p>;
        },
      }}
      urlTransform={url => onHistoryLink && historyAnchor(url) ? url : defaultUrlTransform(url)}
      skipHtml={!user} disallowedElements={user ? undefined : ['img']} unwrapDisallowed>{text}</ReactMarkdown>
  </div>;
});
