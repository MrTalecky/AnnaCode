// Run with node_modules/.bin/jiti test/chat-history.test.ts
import assert from 'node:assert/strict';
import { pickHistory } from '../ui/chat-history';
import type { Chat } from '../ui/sessions';

const chats = ['project-a', 'project-a', 'project-b', undefined].map((folder, index) => ({
  id: String(index).repeat(32), folder, title: 'Topic '+index,
  entries: [{ kind:'user', id:'f'.repeat(32), text:'marker '+index, at:1700000000000 }],
})) as Chat[];
const [origin, sibling, foreign, unassigned] = chats;
assert.deepEqual(pickHistory(chats,{kind:'search',query:'marker'},origin.id).messages.map(m=>m.text).sort(),['marker 0','marker 1']);
assert.deepEqual(pickHistory(chats,{kind:'recent'},origin.id).chats?.map(c=>c.chat_id),[sibling.id]);
assert.deepEqual(pickHistory(chats,{kind:'search',query:'marker'},unassigned.id).messages.map(m=>m.text),['marker 3']);
assert.throws(()=>pickHistory(chats,{kind:'read',chat_id:foreign.id,message_id:'f'.repeat(32)},origin.id),/outside/);
assert.throws(()=>pickHistory(chats,{kind:'recent'},'missing'),/unavailable/);
assert.equal(pickHistory(chats,{kind:'search',query:'marker'}).messages.length,4);

// A non-breaking hyphen from a pasted issue ID is the same identifier.
// Keep the original text, offsets, project boundary and issue-number boundary.
const pair = [origin,sibling,foreign].map((chat,i) => ({...chat, entries:[
  {kind:'user' as const,id:'a'.repeat(32),text:['ACK-271 до записи','🟦'.repeat(120)+'ACK‑271 после sync','ACK-271 secret'][i]},
  {kind:'user' as const,id:'b'.repeat(32),text:'ACK-2710 not this issue'},
]})) as Chat[];
const hits = pickHistory(pair,{kind:'search',query:'ACK-271'},origin.id).messages;
assert.equal(hits.length,2);
assert(hits.some(m=>m.text.includes('ACK‑271') && m.match_offset===140));
assert(hits.every(m=>!m.text.includes('secret') && !m.text.includes('2710')));
assert.equal(pickHistory(pair,{kind:'search',query:'ACK-271 sync'},origin.id).messages.length,1);
