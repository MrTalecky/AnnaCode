export function webLink(value: string | null | undefined): string | undefined {
  if (!value || !/^https?:\/\//iu.test(value)) return;
  try {
    const url = new URL(value);
    if (!url.username && !url.password) return url.href;
  } catch { /* Leave an invalid link as text. */ }
}

const blocks = new Set(['P', 'DIV', 'SECTION', 'ARTICLE', 'BLOCKQUOTE', 'PRE', 'UL', 'OL', 'TABLE', 'H1', 'H2', 'H3', 'H4', 'H5', 'H6']);
const invisible = new Set(['SCRIPT', 'STYLE', 'TEMPLATE', 'NOSCRIPT', 'SVG', 'IFRAME', 'BUTTON']);

export function linksFromClipboard(clipboard: DataTransfer): string | undefined {
  const html = clipboard.getData('text/html');
  if (!html || html.length > 1024 * 1024) return;
  const template = document.createElement('template');
  template.innerHTML = html;
  const links = Array.from(template.content.querySelectorAll('a[href]')).filter(anchor => webLink(anchor.getAttribute('href')));
  const plain = clipboard.getData('text/plain');
  if (!links.length || links.every(anchor => plain.includes(anchor.getAttribute('href')!))) return;

  function markdown(node: Node): string {
    if (node.nodeType === Node.TEXT_NODE) return (node.textContent ?? '').replace(/\s+/gu, ' ');
    if (!(node instanceof Element) || invisible.has(node.tagName) || node.hasAttribute('hidden')) return '';
    const tag = node.tagName;
    if (tag === 'BR') return '\n';
    const children = Array.from(node.childNodes, markdown).join('');
    const href = tag === 'A' ? webLink(node.getAttribute('href')) : undefined;
    if (href && children.trim()) return `[${children.trim().replace(/[\\\[\]]/gu, '\\$&')}](<${href}>)`;
    if (/^H[1-6]$/u.test(tag)) return `\n\n${'#'.repeat(Number(tag[1]))} ${children.trim()}\n\n`;
    if (tag === 'LI') {
      const list = node.parentElement;
      const index = list?.tagName === 'OL' ? Array.from(list.children).indexOf(node) + 1 : 0;
      return `\n${index ? `${index}.` : '-'} ${children.trim()}\n`;
    }
    if (tag === 'PRE') return `\n\n\`\`\`\n${node.textContent?.trimEnd() ?? ''}\n\`\`\`\n\n`;
    if (tag === 'TR') return `\n${children.trim()}\n`;
    if (tag === 'TD' || tag === 'TH') return `${children.trim()}\t`;
    return blocks.has(tag) ? `\n\n${children.trim()}\n\n` : children;
  }

  return Array.from(template.content.childNodes, markdown).join('').replace(/\n(?:[ \t]*\n){2,}/gu, '\n\n').trim() || undefined;
}

export function messageClipboardHtml(button: HTMLButtonElement): string | undefined {
  const message = button.closest('[data-message-id]')?.querySelector('.assistant-markdown');
  if (!message || !Array.from(message.querySelectorAll('a[href]')).some(anchor => webLink(anchor.getAttribute('href')))) return;
  const wrapper = document.createElement('div');
  const allowed = new Set(['A', 'P', 'UL', 'OL', 'LI', 'BR', 'HR', 'STRONG', 'EM', 'DEL', 'BLOCKQUOTE', 'PRE', 'CODE',
    'TABLE', 'THEAD', 'TBODY', 'TR', 'TH', 'TD', 'H1', 'H2', 'H3', 'H4', 'H5', 'H6']);

  function append(node: Node, target: HTMLElement) {
    if (node.nodeType === Node.TEXT_NODE) {
      target.append(node.textContent ?? '');
      return;
    }
    if (!(node instanceof Element) || invisible.has(node.tagName) || node.matches('[role="status"], .table-actions')) return;
    const href = node.tagName === 'A' ? webLink(node.getAttribute('href')) : undefined;
    if (allowed.has(node.tagName) && (node.tagName !== 'A' || href)) {
      const element = document.createElement(node.tagName.toLowerCase());
      if (href) element.setAttribute('href', href);
      target.appendChild(element);
      target = element;
    }
    for (const child of node.childNodes) append(child, target);
  }

  for (const child of message.childNodes) append(child, wrapper);
  return wrapper.innerHTML;
}
