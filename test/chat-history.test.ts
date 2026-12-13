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
