import { useMemo } from 'react';
import hljs from 'highlight.js/lib/common';
import { CodeBlock, CodeBlockContent, CodeBlockHeader, CodeBlockTitle, CodeBlockCopyButton } from './shadcn/code-block';

const aliases: Record<string, string> = { tsx: 'typescript', jsx: 'javascript', mjs: 'javascript', jsonc: 'json', sh: 'bash', zsh: 'bash' };

export function HighlightedCode({ text, title, language = '' }: { text: string; title: string; language?: string }) {
  const html = useMemo(() => {
    const extension = language.toLowerCase();
    const grammar = aliases[extension] ?? extension;
    if (hljs.getLanguage(grammar)) return hljs.highlight(text, { language: grammar }).value;
  }, [text, language]);
  return <CodeBlock className="source-block"><CodeBlockHeader><CodeBlockTitle>{title}</CodeBlockTitle>
    <CodeBlockCopyButton value={text}/></CodeBlockHeader><CodeBlockContent>
    {html === undefined ? text : <span dangerouslySetInnerHTML={{ __html: html }}/>}
  </CodeBlockContent></CodeBlock>;
}
