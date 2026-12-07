import { useEffect, useMemo, useRef, useState } from 'react';
import { MessageSquarePlus } from 'lucide-react';
import { Button } from './arc/button/button';
import { Textarea } from './arc/textarea/textarea';
import hljs from 'highlight.js/lib/common';
import dockerfile from 'highlight.js/lib/languages/dockerfile';
import protobuf from 'highlight.js/lib/languages/protobuf';
import { CodeBlock, CodeBlockContent, CodeBlockLine, CodeBlockHeader, CodeBlockTitle, CodeBlockCopyButton } from './shadcn/code-block';

hljs.registerLanguage('dockerfile', dockerfile);
hljs.registerLanguage('protobuf', protobuf);

const aliases: Record<string, string> = { proto: 'protobuf', mk: 'makefile', cjs: 'javascript', cts: 'typescript', mts: 'typescript', tsx: 'typescript', jsx: 'javascript', mjs: 'javascript', jsonc: 'json', sh: 'bash', zsh: 'bash', yml: 'yaml' };

function sourceLanguage(path: string) {
  const name = path.split('/').at(-1)?.toLowerCase() ?? '';
  if (/^(dockerfile|containerfile)(\.|$)/.test(name)) return 'dockerfile';
  if (/^(gnu)?makefile(\.|$)/.test(name)) return 'makefile';
  const extension = name.split('.').at(-1) ?? '';
  return aliases[extension] ?? extension;
}

export function highlightDiffLine(text: string, path: string) {
  const language = sourceLanguage(path);
  return hljs.getLanguage(language) ? hljs.highlight(text, { language }).value : undefined;
}

export type SourceRange = readonly [start: number, end: number];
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

export function HighlightedCode({ text, title, language = '', discussion, range }: {
  text: string; title: string; language?: string; discussion?: SourceDiscussion; range?: SourceRange;
}) {
  const grammar = sourceLanguage(title);
  const lang = hljs.getLanguage(grammar) ? grammar : sourceLanguage(language);
  const lines = useMemo(() => text.replace(/\r?\n$/, '').split(/\r?\n/), [text]);
  const html = useMemo(() => highlightedLines(text, lang), [text, lang]);
  const firstCitationLine = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    firstCitationLine.current?.scrollIntoView({ block: 'center', inline: 'nearest' });
  }, [range, text]);
  const [selected, select] = useState<number>();
  const [note, setNote] = useState('');
  return <CodeBlock className="source-block">
    <CodeBlockHeader><CodeBlockTitle>{title}</CodeBlockTitle><CodeBlockCopyButton value={text}/></CodeBlockHeader>
    <CodeBlockContent lineNumbers aria-label="Source code">{lines.map((line, index) =>
      <CodeBlockLine key={index} ref={range?.[0] === index + 1 ? firstCitationLine : undefined}
        data-cited-line={range && index + 1 >= range[0] && index + 1 <= range[1] ? index + 1 : undefined} data-commented={selected === index || undefined}>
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
      <Textarea label={'Comment on line ' + (selected + 1)} aria-label="Source line comment" autoFocus maxLength={2000}
        value={note} onChange={event => setNote(event.target.value)}/>
      <div className="review-note-actions"><Button size="sm" type="submit" disabled={!note.trim()}>Add comment</Button>
        <Button size="sm" variant="ghost" type="button" onClick={() => select(undefined)}>Cancel</Button></div>
    </form>}
  </CodeBlock>;
}
