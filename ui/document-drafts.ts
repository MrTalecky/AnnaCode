export type DocumentDraft = { original: string; text: string; source: boolean };

const drafts = new Map<string, DocumentDraft>();
const channel = typeof BroadcastChannel === 'undefined' ? undefined : new BroadcastChannel('annacode-open-file-drafts');

function update(key: string, value: DocumentDraft | undefined) {
  if (value) drafts.set(key, value);
  else drafts.delete(key);
}

channel?.addEventListener('message', ({ data }) => {
  if (typeof data?.key === 'string') update(data.key, data.value);
});

export const documentDraftKey = (sessionId: string, workspace: string, path: string) =>
  JSON.stringify([sessionId, workspace, path]);

export function readDocumentDraft(key: string) {
  return drafts.get(key);
}

export function storeDocumentDraft(key: string, value?: DocumentDraft) {
  update(key, value);
  channel?.postMessage({ key, value });
}
