import { useMemo, useState } from 'react';
import { MessageSquarePlus } from 'lucide-react';
import hljs from 'highlight.js/lib/common';
import { CodeBlock, CodeBlockContent, CodeBlockLine, CodeBlockHeader, CodeBlockTitle, CodeBlockCopyButton } from './shadcn/code-block';

const aliases: Record<string, string> = { tsx: 'typescript', jsx: 'javascript', mjs: 'javascript', jsonc: 'json', sh: 'bash', zsh: 'bash', yml: 'yaml' };

export function highlightDiffLine(text: string, path: string) {
  const extension = path.split('.').pop()?.toLowerCase() ?? '';
  const language = aliases[extension] ?? extension;
  return hljs.getLanguage(language) ? hljs.highlight(text, { language }).value : undefined;
}

export type SourceDiscussion = { add: (line: number, text: string, note: string) => void };

function highlightedLines(text: string, grammar: string) {
  if (!hljs.getLanguage(grammar)) return [];
  const fragment = document.createElement('template');
  fragment.innerHTML = hljs.highlight(text, { language: grammar }).value;
  const lines = [''];
  const append = (node: Node, wrappers: string[]) => {
    if (node instanceof HTMLElement) {
      node.childNodes.forEach(child => append(child, [...wrappers, node.className]));
    } else {
      (node.textContent ?? '').split('\n').forEach((part, index) => {
        if (index) lines.push('');
        const escaped = part.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');
        lines[lines.length - 1] += wrappers.reduceRight((html, token) => '<span class="' + token + '">' + html + '</span>', escaped);
      });
    }
  };
  fragment.content.childNodes.forEach(node => append(node, []));
  return lines;
}

export function HighlightedCode({ text, title, language = '', discussion }: {
  text: string; title: string; language?: string; discussion?: SourceDiscussion;
}) {
  const ext = language.toLowerCase();
  const lines = useMemo(() => text.replace(/\r?\n$/, '').split(/\r?\n/), [text]);
  const html = useMemo(() => highlightedLines(text, aliases[ext] ?? ext), [text, ext]);
  const [selected, select] = useState<number>();
  const [note, setNote] = useState('');
  return <CodeBlock className="source-block">
    <CodeBlockHeader><CodeBlockTitle>{title}</CodeBlockTitle><CodeBlockCopyButton value={text}/></CodeBlockHeader>
    <CodeBlockContent lineNumbers aria-label="Source code">{lines.map((line, index) =>
      <CodeBlockLine key={index}>
        {discussion && <button className="source-comment" type="button" aria-label={'Comment on line ' + (index + 1)}
          aria-expanded={selected === index} onClick={() => { select(selected === index ? undefined : index); setNote(''); }}>
          <MessageSquarePlus size={13}/>
        </button>}
        {html[index] ? <span dangerouslySetInnerHTML={{ __html: html[index] }}/> : line || '\n'}
      </CodeBlockLine>)}</CodeBlockContent>
    {selected !== undefined && discussion && <form className="review-note-form source-note" onSubmit={event => {
      event.preventDefault();
      if (!note.trim()) return;
      discussion.add(selected + 1, lines[selected], note.trim());
      select(undefined);
    }}>
      <label>Comment on line {selected + 1}<textarea aria-label="Source line comment" autoFocus maxLength={2000}
        value={note} onChange={event => setNote(event.target.value)}/></label>
      <div className="review-note-actions"><button type="submit" disabled={!note.trim()}>Add comment</button>
        <button type="button" onClick={() => select(undefined)}>Cancel</button></div>
    </form>}
  </CodeBlock>;
}
