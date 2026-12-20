// Disposable setup only. Run before launching the two unchanged release bundles.
import { invoke } from '@tauri-apps/api/core';
import { newChat, storeChats, restoreChats } from './sessions';
import { openProjectSession } from './desktop';
async function seed(){
  const folder=await invoke('qa_stage',{status:'start'});
  if(localStorage.getItem('agent-harness/workbench/v1') !== null) throw Error('Expected fresh WebKit profile');
  const chat={...newChat(undefined,'code'),title:'Update QA 614',renamed:true,folder,
    connection:{model:'qwen3:4b-instruct',catalog:'ollama',baseUrl:'http://127.0.0.1:11438/v1',contextTokens:32768}};
  await openProjectSession(chat.id,folder,true);
  await storeChats([chat],chat.id);
  if((await restoreChats()).active!==chat.id) throw Error('Save failed');
  await new Promise(resolve=>setTimeout(resolve,1500));
  await invoke('qa_stage',{status:'seeded '+chat.id});
}
seed().catch(e=>invoke('qa_stage',{status:'failed '+String(e).slice(0,100)}));
