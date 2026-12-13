import { createContext, memo, useContext, useRef, useState, type ReactNode } from 'react';
import { FileText, SquareArrowOutUpRight } from 'lucide-react';
import ReactMarkdown, { defaultUrlTransform, type Components } from 'react-markdown';
import remarkGfm from 'remark-gfm';
import { openArtifact, openMessageLink, type Artifact } from '../desktop';
import { HighlightedCode, type SourceRange } from './highlighted-code';
import { CopyAction } from './reply-actions';
import { historyAnchor, type HistoryAnchor } from '../chat-history';
import type { ArtifactDelivery } from '../sessions';
import { webLink } from '../message-clipboard';
import { supportsStreamInk, useStreamInk } from './stream-ink';

export function MessageLink({ href, children, onHistoryLink, artifact, showReference, onProjectLink, compactCitation }: {
  href?: string; children?: ReactNode; onHistoryLink?: (anchor: HistoryAnchor) => boolean; artifact?: Artifact; showReference?: boolean;
  onProjectLink?: (path: string, range?: SourceRange) => void; compactCitation?: boolean;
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
  if (projectPath && onProjectLink) {
    const range = projectSourceRange(href);
    return <a className="message-project-link" href={href} title={range ? projectPath + ':' + range.join('–') : projectPath}
      onClick={event => { event.preventDefault(); onProjectLink(projectPath, range && [...range]); }}><FileText size="1em" aria-hidden="true" />{children}</a>;
  }
  if (!href || (!artifact && !webLink(href))) return showReference && href && !/^(?:[\w+.-]+:|\/\/)/u.test(href)
    ? <span className="message-file-reference" title={href}>{children}</span> : <span>{children}</span>;
  const citation = compactCitation && !artifact && citationLabel(href, children);
  return <><a className={artifact ? "message-artifact-link" : citation ? "message-citation" : undefined} title={citation ? href : undefined} href={href} target="_blank" rel="noopener noreferrer" onClick={event => {
    event.preventDefault();
    setError('');
    const opening = artifact ? openArtifact(artifact) : openMessageLink(href);
    opening.catch(problem => setError(String(problem)));
  }}>{artifact && <SquareArrowOutUpRight size="1em" aria-hidden="true" />}{citation ? <>{citation.host}<sup>{citation.index}</sup></> : children}</a>{error && <span className="message-link-error" role="status"> {error}</span>}</>;
}

function citationLabel(href: string, children: ReactNode) {
  if (typeof children !== 'string') return;
  const match = /^([^\s]+) · (\d+(?:[–-]\d+)?)$/u.exec(children);
  if (!match) return;
  const host = new URL(href).hostname.replace(/^www\./i, '');
  if (host !== match[1].toLowerCase().replace(/^www\./i, '')) return;
  return { host, index: match[2] };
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

type MarkdownContextValue = {
  onHistoryLink?: (anchor: HistoryAnchor) => boolean;
  onProjectLink?: (path: string, range?: SourceRange) => void;
  artifactDelivery?: ArtifactDelivery;
  artifactCards?: Artifact[];
  user: boolean;
};

const MarkdownContext = createContext<MarkdownContextValue>({ user: false });

function resolveArtifact({ artifactDelivery, artifactCards }: MarkdownContextValue, href?: string) {
  if (!artifactDelivery) return;
  const path = artifactPath(href);
  if (!path) return;
  const card = artifactCards?.find(file => file.path === path && file.project === artifactDelivery.project);
  return { file: card ?? { project: artifactDelivery.project, path }, duplicate: !!card && !artifactDelivery.keepLinks };
}

// Component identities must survive each Markdown update so settled blocks stay mounted.
const components: Components = {
  a: function ReplyLink({ href, children }) {
    const context = useContext(MarkdownContext);
    const artifact = resolveArtifact(context, href);
    if (artifact?.duplicate) return <>{children}</>;
    return <MessageLink href={href} onHistoryLink={context.onHistoryLink} artifact={artifact?.file} showReference={context.user}
      onProjectLink={context.onProjectLink} compactCitation={!context.user}>{children}</MessageLink>;
  },
  img: ({ alt }) => <span>{alt}</span>,
  p: function ReplyParagraph({ node, children }) {
    const context = useContext(MarkdownContext);
    const content = node?.children.filter(child => child.type !== 'text' || child.value.trim());
    if (context.artifactDelivery && content?.length && content.every(child => child.type === 'element' && child.tagName === 'a'
      && typeof child.properties.href === 'string' && resolveArtifact(context, child.properties.href)?.duplicate)) return null;
    return <p>{children}</p>;
  },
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
// Cache only immutable parsed elements. Links resolve against the current
// provider on mount. Weak keys release the tree when its message is removed.
let cachedCharacters = 0;
let parsed = new WeakMap<object, { text: string; history: boolean; user: boolean; tree: ReactNode }>();
const MarkdownBody = memo(function MarkdownBody({ message, text, history, user }: {
  message?: object; text: string; history: boolean; user: boolean;
}) {
  const prior = message && parsed.get(message);
  if (prior && prior.text === text && prior.history === history && prior.user === user) return prior.tree;
  const tree = ReactMarkdown({ children: text, remarkPlugins: plugins, components,
    urlTransform: history ? historyUrlTransform : defaultUrlTransform,
    skipHtml: !user, disallowedElements: user ? undefined : hiddenReplyElements, unwrapDisallowed: true });
  if (message && text.length <= 64000) {
    if (cachedCharacters + text.length > 500000) {
      parsed = new WeakMap();
      cachedCharacters = 0;
    }
    cachedCharacters += text.length;
    parsed.set(message, { text, history, user, tree });
  }
  return tree;
});
const hiddenReplyElements = ['img'];

function historyUrlTransform(url: string) {
  return historyAnchor(url) ? url : defaultUrlTransform(url);
}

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

function projectSourceRange(href?: string): SourceRange | undefined {
  const match = href?.match(/#L([1-9]\d*)(?:-L?([1-9]\d*))?$/u);
  if (!match) return;
  const start = Number(match[1]);
  const end = match[2] ? Number(match[2]) : start;
  if (Number.isSafeInteger(start) && Number.isSafeInteger(end) && end >= start) return [start, end];
}

export const MarkdownReply = memo(function MarkdownReply({ message, text, onHistoryLink, artifactDelivery, artifactCards, onProjectLink, user = false, streaming = false }: {
  message?: object; text: string; onHistoryLink?: (anchor: HistoryAnchor) => boolean;
  artifactDelivery?: ArtifactDelivery; artifactCards?: Artifact[]; user?: boolean; onProjectLink?: (path: string, range?: SourceRange) => void; streaming?: boolean;
}) {
  const ink = useStreamInk(text, streaming);
  return <div ref={ink} data-ink-reveal={streaming && supportsStreamInk || undefined} className={user ? 'assistant-markdown user-markdown' : 'assistant-markdown'} data-streaming={streaming || undefined}>
    <MarkdownContext.Provider value={{ artifactDelivery, artifactCards, onHistoryLink, onProjectLink, user }}>
      <MarkdownBody message={streaming ? undefined : message} text={text} history={!!onHistoryLink} user={user} />
    </MarkdownContext.Provider>
  </div>;
});
