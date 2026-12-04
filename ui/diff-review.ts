import type { WorktreeDiff } from './desktop';

export type DiffLineAnchor = {
  workspace: string;
  path: string;
  line: number;
  text: string;
  base?: string;
};

export type DiffComment = {
  id: string;
  anchor: DiffLineAnchor;
  text: string;
  sent?: boolean;
};

type DiffRow = {
  raw: string;
  oldLine?: number;
  newLine?: number;
  kind?: 'added' | 'removed';
  anchor?: DiffLineAnchor;
};

const gitPathEscapes: Record<string, string> = {
  a: '\x07', b: '\b', t: '\t', n: '\n', v: '\v', f: '\f', r: '\r', '"': '"', '\\': '\\',
};

function patchPath(header: string, prefix: string) {
  const raw = header.split('\t', 1)[0];
  const path = raw.startsWith('"') && raw.endsWith('"')
    ? raw.slice(1, -1).replace(/\\([abtnvfr"\\]|[0-7]{3})/gu, (_, escape: string) =>
      gitPathEscapes[escape] ?? String.fromCharCode(Number.parseInt(escape, 8)))
    : raw;
  return path.startsWith(prefix) ? path.slice(prefix.length) : undefined;
}

export function reviewRows(diff: WorktreeDiff): DiffRow[] {
  let oldPath: string | undefined;
  let newPath: string | undefined;
  let hunk: { old: number; oldCount: number; next: number; nextCount: number } | undefined;

  return diff.patch.replace(/\n$/u, '').split('\n').map(raw => {
    if (hunk && (hunk.oldCount > 0 || hunk.nextCount > 0)) {
      if (raw.startsWith(' ')) {
        const oldLine = hunk.old++;
        const newLine = hunk.next++;
        hunk.oldCount--;
        hunk.nextCount--;
        return { raw, oldLine, newLine, anchor: anchor(newPath, newLine, raw) };
      }
      if (raw.startsWith('+')) {
        const newLine = hunk.next++;
        hunk.nextCount--;
        return { raw, newLine, kind: 'added', anchor: anchor(newPath, newLine, raw) };
      }
      if (raw.startsWith('-')) {
        const oldLine = hunk.old++;
        hunk.oldCount--;
        return { raw, oldLine, kind: 'removed', anchor: diff.base ? anchor(oldPath, oldLine, raw, diff.base) : undefined };
      }
      if (raw.startsWith('\\')) return { raw };
      hunk = undefined;
    }

    if (raw.startsWith('diff --git ')) {
      oldPath = undefined;
      newPath = undefined;
    } else if (raw.startsWith('--- ')) {
      oldPath = patchPath(raw.slice(4), 'a/');
    } else if (raw.startsWith('+++ ')) {
      newPath = patchPath(raw.slice(4), 'b/');
    } else {
      const match = raw.match(/^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/u);
      if (match) hunk = { old: Number(match[1]), oldCount: Number(match[2] ?? 1), next: Number(match[3]), nextCount: Number(match[4] ?? 1) };
    }
    return { raw };
  });

  function anchor(path: string | undefined, line: number, raw: string, base?: string): DiffLineAnchor | undefined {
    if (!path || !diff.workspace || line < 1) return;
    return { workspace: diff.workspace, path, line, text: raw.slice(1).replace(/\r$/u, ''), base };
  }
}

export function diffLocation(anchor: DiffLineAnchor) {
  return `${anchor.path}:${anchor.line}${anchor.base ? ' (base)' : ''}`;
}

export function reviewMessage(comments: DiffComment[]) {
  return [
    'Review comments from this Code session. Re-read the current source before making changes. The quoted source lines are snapshots for context.',
    ...comments.map(({ anchor, text }) => [
      diffLocation(anchor) + (anchor.base ? ` · commit ${anchor.base}` : ''),
      'Source line: ' + JSON.stringify(anchor.text),
      text,
    ].join('\n')),
  ].join('\n\n');
}

export type SplitDiffRow = { label: string; file?: boolean; omitted?: boolean } | { left?: DiffRow; right?: DiffRow; path: string };

export function splitDiffRows(diff: WorktreeDiff): SplitDiffRow[] {
  const output: SplitDiffRow[] = [];
  let path = '';
  let nextOld = 1;
  let removed: DiffRow[] = [];
  let added: DiffRow[] = [];
  const flush = () => {
    for (let i = 0; i < Math.max(removed.length, added.length); i++)
      output.push({ path, left: removed[i], right: added[i] });
    removed = [];
    added = [];
  };
  for (const row of reviewRows(diff)) {
    if (row.oldLine !== undefined) nextOld = row.oldLine + 1;
    if (row.kind === 'removed') { removed.push(row); continue; }
    if (row.kind === 'added') { added.push(row); continue; }
    flush();
    if (row.newLine !== undefined) {
      output.push({ path, left: row, right: row });
    } else if (row.raw.startsWith('diff --git ')) {
      nextOld = 1;
      path = '';
      output.push({ label: row.raw.slice(11), file: true });
    } else if (row.raw.startsWith('--- ') || row.raw.startsWith('+++ ')) {
      path = patchPath(row.raw.slice(4), row.raw.startsWith('+++') ? 'b/' : 'a/') ?? path;
    } else if (row.raw.startsWith('@@ ')) {
      const hunk = row.raw.match(/^@@ -(\d+)(?:,(\d+))? /u);
      if (!hunk) { output.push({ label: row.raw }); continue; }
      // For an insertion Git names the preceding line and gives it a count of zero.
      const first = Number(hunk[1]) + (hunk[2] === '0' ? 1 : 0);
      if (first > nextOld) output.push({ label: (first - nextOld) + ' unchanged lines', omitted: true });
      nextOld = first;
    } else if (!row.raw.startsWith('index ')) {
      output.push({ label: row.raw });
    }
  }
  flush();
  return output;
}

export type DiffFile = {
  label: string;
  added: number;
  removed: number;
  rows: { row: SplitDiffRow; index: number }[];
};

export function diffFiles(diff: WorktreeDiff): DiffFile[] {
  const files: DiffFile[] = [];
  let file: DiffFile | undefined;
  for (const [index, row] of splitDiffRows(diff).entries()) {
    if ('label' in row && row.file) {
      file = { label: row.label, added: 0, removed: 0, rows: [] };
      files.push(file);
      continue;
    }
    if (!file) {
      file = { label: 'Patch', added: 0, removed: 0, rows: [] };
      files.push(file);
    }
    if ('path' in row) {
      if (row.path) file.label = row.path;
      if (row.right?.kind === 'added') file.added++;
      if (row.left?.kind === 'removed') file.removed++;
    } else if (row.label.startsWith('rename to ')) {
      file.label = patchPath(row.label.slice('rename to '.length), '') ?? file.label;
    }
    file.rows.push({ row, index });
  }
  return files;
}
