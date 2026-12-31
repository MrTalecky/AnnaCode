import { checkChatSidebar, openLibrary } from './chat-sidebar.mjs';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';
import { createServer } from 'node:http';
import fs from 'node:fs/promises';
import { chromium, webkit } from 'playwright';
import { checkRecentSessions } from './recent-sessions.mjs';
import { previewPdf } from './project-preview-fixture.mjs';

const root = fileURLToPath(new URL('../', import.meta.url));
const csp = JSON.parse(await fs.readFile(root+'/src-tauri/tauri.conf.json')).app.security.csp;
const server = createServer(async (req,res) => {
  const path = new URL(req.url,'http://localhost').pathname;
  const previews = {
    '/fixture-preview.html': '<h1>Development preview fixture</h1>',
    '/fixture-settings': '<h1>Preview settings</h1><a href="/fixture-guide">Open preview guide</a>',
    '/fixture-guide': `<h1>Preview guide</h1><button onclick="history.pushState({},'','/fixture-spa?tab=overview#example')">Open SPA route</button>`,
    '/fixture-spa': '<h1>SPA route loaded directly</h1>',
  };
  if (previews[path]) {
    res.setHeader('content-type','text/html');
    res.end('<!doctype html><title>Fixture preview</title>' + previews[path]);
    return;
  }
  if (path !== '/' && !path.startsWith('/assets/')) { res.writeHead(404); res.end(); return; }
  res.setHeader('content-security-policy',csp);
  res.setHeader('content-type',{'/':'text/html',html:'text/html',js:'text/javascript',mjs:'text/javascript',css:'text/css',woff2:'font/woff2'}[path.split('.').at(-1)] ?? 'application/octet-stream');
  try { res.end(await fs.readFile(root+'/dist'+(path==='/'?'/index.html':path))); } catch { res.statusCode=404; res.end(); }
});
const origin = await new Promise(resolve => server.listen(0,'127.0.0.1',() => resolve('http://127.0.0.1:'+server.address().port)));
const chatId = 'a'.repeat(32);
const worktreeChatId = '7'.repeat(32);
const optimizationReport = JSON.parse(await fs.readFile(root+'/evals/goal-retention/pilot-report.json'));
try {
  for (const [engine, launch] of [
    ['Chromium',()=>chromium.launch({channel:process.env.CHROME_CHANNEL})],
    ['WebKit',()=>webkit.launch()],
  ]) {
    if (process.env.ANNACODE_PERF_QA && engine !== (process.env.ANNACODE_PERF_ENGINE || 'WebKit')) continue;
    if (process.env.ANNACODE_PLUGIN_GALLERY && engine !== 'WebKit') continue;
    const browser = await launch();
    try {
      const context = await browser.newContext({deviceScaleFactor:process.env.ANNACODE_PLUGIN_GALLERY || process.env.ANNACODE_STATUS_QA ? 2 : 1, viewport:{width:1200,height:850},reducedMotion:'reduce'});
      const page = await context.newPage();
      page.setDefaultTimeout(7500);
      const pickerScript = await fs.readFile(root+'/src-tauri/src/preview_picker.js','utf8');
      await context.addInitScript({content: pickerScript + `
        if (window === window.top && location.origin === ${JSON.stringify(origin)}) {
          Object.defineProperty(window,'__AGENT_HARNESS_PREVIEW_PICKER__',{value:'fixture-preview-secret'});
        } else {
          installPreviewPicker('fixture-preview-secret');
        }
      `});
      await page.context().addInitScript(({origin,chatId,worktreeChatId,pdf,optimizationReport})=>{
        if (window!==window.top || location.origin!==origin) return;
        Object.defineProperty(navigator,'userAgent',{value:'Macintosh fixture'});
        window.isTauri = true;

        const key = 'agent-harness/workbench/v1';
        const restoredWorkbench = sessionStorage.getItem('fixture/workbench-restore');
        if (restoredWorkbench) {
          sessionStorage.removeItem('fixture/workbench-restore');
          localStorage.setItem(key, restoredWorkbench);
        }
        const splitFixture = sessionStorage.getItem('fixture/split-state');
        if (splitFixture) {
          sessionStorage.removeItem('fixture/split-state');
          localStorage.setItem(key,splitFixture);
          for (const preference of ['annacode/open-session-split','annacode/session-split-layout','annacode/open-project-panes']) localStorage.removeItem(preference);
        }
        if (!localStorage.getItem(key)) localStorage.setItem(key,JSON.stringify({active:chatId,chats:[{
          id:chatId,mode:'code',greeting:0,title:'Artifact verification',folder:'/tmp/example',worktree:'/tmp/worktree',prompt:'',preset:'custom',
          connection:{baseUrl:'http://127.0.0.1:11478/v1',model:'fixture-model'},entries:[{id:'q',kind:'user',text:'Inspect the project'},{id:'t',kind:'thought',duration:200},{id:'chart',kind:'chat-card',card:{kind:'chart',style:'bar',title:'Weekly builds',y_label:null,x_label:'Day',labels:['Mon','Tue'],series:[{name:'Builds',values:[2,4],x_values:null}]}},{id:'r',kind:'agent',text:'Inspection finished. [Read the project notes](src/README.md). [Implementation notes](src/README.md#L3-L4).',complete:true},
            {id:'skill-drafts',kind:'chat-card',card:{kind:'skill_proposals',proposals:[
              {name:'release-brief',source_id:'builtin:release',description:'When writing a release brief.',instructions:'Summarize the change. Include verification.'},
              {name:'meeting-notes',description:'When recording a meeting.',instructions:'List decisions and owners.',target:'personal:meeting-notes',base_revision:'old-version'}
            ]}},
            {id:'practice',kind:'chat-card',card:{kind:'quiz',title:'Orbit practice',mode:'flashcards',questions:[
              {prompt:'Which planet has prominent rings?',options:['Mars','Saturn'],correct_index:1,
                explanation:'Saturn has bright rings of ice.',hint:'Think of ice rings.'},
              {prompt:'Which planet is closest to the Sun?',options:['Mercury','Earth'],correct_index:0,
                correct_feedback:'Exactly!',explanation:'Mercury has the smallest orbit.'},
            ]}},
            {id:'translated',kind:'chat-card',card:{kind:'translation',source_language:'English',target_language:'Japanese',source_lang:'en',target_lang:'ja',
              source_text:'Thank you for the invitation.',translation:'お招きありがとうございます。',pronunciation:'Omaneki arigatō gozaimasu.',note:'A polite reply.'}},
            {id:'coffee-question',kind:'user',text:'Chart the price of coffee'},
            {id:'coffee-trace',kind:'trace',startedAt:1,duration:1500,outcome:'complete',steps:[
              {id:'reason',kind:'reasoning',at:0,text:'Compare prices'},
              {id:'load',kind:'tool',at:1100,name:'load_tools',input:'{}',status:'succeeded',result:'Loaded'},
              {id:'site',kind:'tool',at:1120,name:'web_read',input:'{}',status:'succeeded',result:'{"url":"https://example.com/docs","content":"Coffee price."}'},
              {id:'draw',kind:'tool',at:1250,name:'show_chart',input:'{}',status:'succeeded',result:'Chart displayed'}]},
            {id:'recipe',kind:'chat-card',card:{kind:'recipe',title:'Berry bowl',servings:2,ingredients:[{name:'Berries',quantity:150,unit:'g'},{name:'Mint',note:'To taste'}],steps:['Mix with the mint.']}},
            {id:'products',kind:'chat-card',card:{kind:'products',title:'Desk lamps',view:'carousel',criteria:['Power'],items:[
              {name:'Arc',price:'€49',thumbnail:'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAACklEQVR4nGNgAAIAAAUAAen63NgAAAAASUVORK5CYII=',values:['8 W'],url:'https://example.com/arc',source:'example.com'},
              {name:'Tilt',price:'€69',values:[null],url:'https://example.com/tilt',source:'example.com'}]}},
            {id:'sports',kind:'chat-card',card:{kind:'sports',title:'Example league',as_of:'Round 2',source:'example.com',url:'https://example.com/league',
              results:[{home:'A',away:'B',score:'2–1',status:'Final'}],standings:[{position:1,team:'A',played:2,points:6}],statistics:[{title:'A vs B',url:'https://example.com/league/match',source:'example.com',rows:[{label:'Shots',home:'12',away:'7'}]}]}},
            {id:'links',kind:'chat-card',card:{kind:'link_collection',title:'Verified reading',links:[{title:'Project handbook',source:'example.com',url:'https://example.com/handbook'}]}},
            {id:'coffee',kind:'chat-card',card:{kind:'chart',style:'line',title:'Coffee price',x_label:'Day',y_label:'Price',labels:['Today','Tomorrow'],series:[{name:'Price',values:[100,400],x_values:null}]}},
            {id:'capacity',kind:'chat-card',card:{kind:'chart',style:'bar',title:'Capacity by region',x_label:'Region',y_label:'Requests / s',labels:['North','South'],series:[{name:'Baseline',values:[-2,24],x_values:null},{name:'Proposed',values:[28,31],x_values:null}]}},
            {id:'latency',kind:'chat-card',card:{kind:'chart',style:'scatter',title:'Load and latency',x_label:'Requests / s',y_label:'Latency (ms)',labels:null,series:[{name:'Baseline',values:[24,38],x_values:[100,240]},{name:'Proposed',values:[17,25],x_values:[120,260]}]}},
            {id:'flow-visual',kind:'chat-card',card:{kind:'diagram',title:'Request flow',direction:'right',nodes:[{id:'gateway',label:'Gateway',detail:'Checks the session.'},{id:'service',label:'Service',kind:'data'}],edges:[{from:'gateway',to:'service',label:'Forward'}]}},
            {id:'wide-flow',kind:'chat-card',card:{kind:'diagram',title:'Wide flow',direction:'right',
              nodes:Array.from({length:10},(_,i)=>({id:'step-'+i,label:'Processing stage '+(i+1)})),
              edges:Array.from({length:9},(_,i)=>({from:'step-'+i,to:'step-'+(i+1)}))}},
            {id:'ohlc',kind:'chat-card',card:{kind:'chart',style:'candlestick',title:'Daily OHLC',x_label:'Day',y_label:'USD',labels:null,series:[],candles:[
              {label:'Mon',open:100,high:110,low:95,close:107},{label:'Tue',open:107,high:112,low:98,close:102}]}},
            {id:'dashboard',kind:'chat-card',card:{kind:'dashboard',title:'Orders dashboard',dimensions:['Week','Region'],
              metrics:[{label:'Orders',aggregate:'sum'},{label:'Latency',unit:'ms',aggregate:'average'}],
              rows:[{labels:['W1','North'],values:[3,100]},{labels:['W2','North'],values:[7,200]},{labels:['W1','South'],values:[20,300]}],
              charts:[{title:'Orders by week',dimension:0,metric:0,style:'line'},{title:'Latency by region',dimension:1,metric:1,style:'bar'}]}},
            {id:'scenario',kind:'chat-card',card:{kind:'interactive',title:'Cache scenarios',control:'slider',control_label:'Cache size',states:[{label:'64 MB',summary:null,metrics:[{label:'Hit rate',value:'40%'}]},{label:'128 MB',summary:null,metrics:[{label:'Hit rate',value:'65%'}]}]}},
            {id:'workspace-question',kind:'user',text:'Update the alignment grid and show the result'},
            {id:'workspace-trace',kind:'trace',startedAt:1,duration:3200,outcome:'complete',outputTokens:6320,steps:[
              {id:'write-file',kind:'tool',callId:'write-file',at:10,name:'replace_text',input:'{}',
                fileAction:{verb:'Edit',path:'src/main.ts',lineDelta:2,lines:{added:3,removed:1}},status:'succeeded',result:'Updated src/main.ts',finishedAt:230}]},
            {id:'workspace-reply',kind:'agent',text:'Updated the grid.\n\n| Shape | Stiffness |\n| --- | ---: |\n| Rectangle | 0.85 |',complete:true},
            {id:'empty-question',kind:'user',text:'Explain the result'},
            {id:'empty-trace',kind:'trace',startedAt:2,duration:200,outcome:'complete',steps:[{id:'empty-model',kind:'model',at:1,round:1}]},
            {id:'linked-question',kind:'user',text:'## Ссылки по проекту\n\n1. [Карточка](https://example.test/issue?q=7#history)\n2. [Матрица](../../tools/matrix.py)\n\nhttps://example.test/docs\n\n[Небезопасная](javascript:alert(1))'},
            {id:'failed-question',kind:'user',text:'Изучи документ'},
            {id:'failed-trace',kind:'trace',startedAt:2,duration:200,outcome:'failed',steps:[
              {id:'good-read',kind:'tool',at:0,name:'read_file',input:'{"path":"README.md"}',status:'succeeded',result:'Document read'},
              {id:'failed-call',kind:'tool',at:1,name:'read_file',input:'{"path":"missing.md"}',status:'failed',result:'Missing file'}]},
            {id:'failed-alert',kind:'error',text:'The model did not return a reply. Ask for a summary of the work so far.'},
            {id:'suggest-question',kind:'user',text:'Что готово?'},
            {id:'suggest-answer',kind:'agent',text:'Готово. Осталось проверить результат.',complete:true}],
        }]}));
        let callback=0;
        window.__TAURI_INTERNALS__={transformCallback:()=>++callback,unregisterCallback:()=>{},invoke:async(command,args)=>{
          if(command==='product_counts'){
            if(args.enabled!==null) window.countsEnabled=args.enabled;
            return {remote:false,counts:{enabled:!!window.countsEnabled,modes:{code:2},outcomes:{completed:1,timeout:1}}};
          }
          if(command==='export_conversation') {
            window.exportedMarkdown = args.markdown;
            return new Promise((resolve, reject) => {
              window.finishExport = result => {
                delete window.finishExport;
                if (result === 'failure') reject(new Error('Fixture save failed'));
                else resolve(result);
              };
            });
          }
          if(command==='copy_text'){window.copied=args.text;window.copiedHtml=args.html;return;}
          if(command==='open_message_link'){window.openedMessageLink=args.url;return;}
          if(command==='voice_model_ready') return !!window.fixtureVoiceDownloaded;
          if(command==='download_voice_model') {
            if (window.holdVoiceDownload) {
              window.downloadId = args.captureId;
              args.progress.onmessage(0);
              return new Promise(resolve => { window.releaseDownload = resolve; });
            }
            window.fixtureVoiceDownloaded = true;
            args.progress.onmessage(1);
            return;
          }
          if(command==='record_dictation') {
            window.voiceOptions = {engine: args.engine, language: args.language, context: args.context};
            window.extendFixtureVoice = text => {
              window.fixtureVoiceText = text;
              args.events.onmessage({type:'transcript',text});
            };
            args.events.onmessage({type:'listening'});
            args.events.onmessage({type:'level',value:.65,seconds:1});
            window.extendFixtureVoice('Live dictated words');
            return new Promise(resolve => { window.finishFixtureVoice = resolve; });
          }
          if(command==='stop_dictation') {
            if (args.discard && args.captureId && args.captureId === window.downloadId) {
              window.holdVoiceDownload = false;
              window.releaseDownload();
              return;
            }
            if (args.discard && window.delayDiscard) {
              window.staleVoice = window.finishFixtureVoice;
              window.delayDiscard = false;
              return;
            }
            window.finishFixtureVoice?.(args.discard ? null : window.fixtureVoiceText);
            return;
          }
          if(command==='set_scheduled_wakeups') { window.fixtureWakeups = args.times; return {}; }
          if(command==='background_updates')return window.fixtureScheduledJob ? [window.fixtureScheduledJob] : [];
          if(command==='ack_background') { window.fixtureScheduledJob = undefined; return {}; }
          if(command==='optimization_pilot_report') return window.latestOptimization ?? optimizationReport;
          if(command==='optimization_status') return { available:true, active:window.activePolicy,
            history: window.latestOptimization ? [window.latestOptimization, {...optimizationReport,run_id:'run-older'}] : [] };
          if(command==='revert_optimization') {window.activePolicy=undefined;window.reverted=args;return;}
          if(command==='run_optimization_pilot') {
            window.runApproval=args;
            return new Promise(resolve => {
              window.finishOptimization = () => resolve(window.latestOptimization = {
                ...optimizationReport, run_id:'run-fixture',
                halo:{synthetic_traces:12,analysis:'Fresh synthetic trace analysis'},
              });
            });
          }
          if(command==='apply_optimization_pilot') { window.appliedOptimization = args; window.activePolicy=optimizationReport.gepa.candidate_policy; return; }
          if (command === 'session_catalog') {
            const worktrees = {[chatId]:'/tmp/worktree'};
            const branchCheckout = sessionStorage.getItem('fixture/branch-worktree');
            if (branchCheckout) worktrees[worktreeChatId] = branchCheckout;
            return {projects:sessionStorage.getItem('fixture/voice-project') ? ['/tmp/OrchardClient'] : [], deleted:[], questions:JSON.parse(sessionStorage.getItem('fixture/questions') ?? '{}'), worktrees};
          }
          if(command==='list_usage') return {loaded_at:Date.now(),sessions:[{id:chatId,turns:[50,36,47,19,64,43,69].map((attempts,i)=>({
            at:Date.now()-(6-i)*86400000,model:{key:'fixture',name:'Test model',provider:'Local'},attempts,completed:attempts,
            input:{tokens:attempts*345,responses:attempts},output:{tokens:attempts*70,responses:attempts},rate_limits:null,
          }))}]};
          if(command==='list_artifacts')return window.fixtureArtifacts ?? {files:[],errors:[]};
          if(command==='branch_code_session') { window.branchedCode = args; return; }
          if(command==='preview_artifact' && window.rejectRead && args.path==='offline-tally.webapp.html')throw Error('Saved file unreadable');
          if(command==='preview_artifact' && window.rebuilt && args.path==='offline-tally.webapp.html')return {kind:'interactive_app',content:'<script>/* rebuilt */</script>'};
          if(command==='preview_artifact' && args.path==='offline-tally.webapp.html')
            return {kind:'interactive_app',content:'<!-- annacode-web-source:'+btoa('export default function App() { return <button>Count</button> }')+' -->\n'+' '.repeat(120000)+'<button>Count</button>'};
          if(command==='interactive_artifact_surface') return {loading:false,error:null};
          if(command==='install_artifact_app') {
            window.fixtureInstallCalls = [...(window.fixtureInstallCalls ?? []), args];
            return {path:'/tmp/Offline Tally.app',launch_error:null};
          }
          if(command==='preview_artifact' && args.path==='sample.docx')
            return {kind:'text',format:'txt',content:'Office fixture',revision:window.officeHash ?? 'a'.repeat(64)};
          if(command==='open_artifact_in_editor' && args.path==='sample.docx' && args.editor==='pages' && args.expectedRevision==='a'.repeat(64))
            return args.expectedRevision;
          if(command==='preview_artifact' && args.path==='preview-states.txt') {
            if (window.fixturePreviewDelay) await new Promise(resolve => setTimeout(resolve, 600));
            if (window.fixturePreviewError) throw Error('Fixture preview unavailable');
            return {kind:'text',format:'txt',content:window.fixturePreviewText ?? 'Initial artifact'};
          }
          if(command==='export_artifact' && args.path==='preview-states.txt') {
            if (window.fixtureExportError) throw Error('Fixture save failed');
            return window.fixtureExportSaved ?? false;
          }
          if(command==='preview_artifact' && window.sampleNotes?.[args.path])
            return {kind:'text',format:'markdown',content:window.sampleNotes[args.path]};
          if(command==='preview_artifact' && args.path==='release-notes.md') {
            return {kind:'text',format:'markdown',content:'# Release checklist\n\nVerify the project before publishing.'};
          }
          if(command==='plan_project_threads') return args.prompt === 'Write the announcement and draft a separate FAQ'
            ? ['Write the announcement', 'Draft the FAQ'] : [];
          if(command==='create_project') { window.fixtureProjectRequest = args; return '/tmp/'+args.name; }
          if(['get_project_context','change_project_folder','save_project_context','import_project_references','import_project_source','import_project_artifact','pin_project_reference'].includes(command)){
            const key='fixture/context/'+args.project;
            const context=JSON.parse(localStorage.getItem(key) || '{"instructions":"","memory":"","files":[],"folders":[]}');
            if(command==='change_project_folder') context.folders=args.remove ? [] : ['/tmp/linked'];
            if(command==='save_project_context') Object.assign(context,{instructions:args.instructions,memory:args.memory});
            if(command==='import_project_references') context.files=args.files.map(file=>({id:file.name,name:file.name,pinned:false}));
            if(command==='import_project_source' || command==='import_project_artifact'){
              const name=args.name ?? args.path;
              context.files.push({id:name,name,pinned:false});
            }
            if(command==='pin_project_reference') context.files.find(file=>file.id===args.id).pinned=args.pinned;
            localStorage.setItem(key,JSON.stringify(context));
            return context;
          }
          if(command==='read_plugin_skill')return {...window.personal,source:'---\nname: notes-test\n---\n# Notes',revision:'abc'};
          if(command==='github_search'){
            window.searchTerm=args.query;
            return ['example/docs','another/docs'].map(repo=>({repo,description:'Documentation',stars:123}));
          }
          if(command==='github_catalog'){
            window.repoRequest=args;
            return {sha:'a'.repeat(40),paths:['skills/design/SKILL.md','packages/docs/server.json']};
          }
          if(command==='github_review'){
            return args.source.path.endsWith('server.json')
              ? {title:'Docs',kind:'server',target:'npx example@1.2.3',hash:'review-server',files:0}
              : {title:'Design',kind:'skill',target:null,hash:'review-skill',files:2};
          }
          if(command==='github_install'){
            window.githubInstall=args;
            return {name:'design',folder:'/tmp/design',enabled:true,skills:[],servers:[],agents:[],issues:[],installed:true};
          }
          if(command==='connect_service'){
            if(args.service==='context7'){
              window.connectionAttempts=(window.connectionAttempts||0)+1;
              return window.installed={installed:true,service:'context7',name:'context7',displayName:'Context7',folder:'/sample/ctx',enabled:true,issues:[],agents:[],skills:[],
                servers:[{id:'service:context7',label:'context7',transport:'http',enabled:true,destination:'https://mcp.context7.com'}]};
            }
            if(args.service==='github') throw new Error('Check your token');
            if(args.service==='linear') return new Promise(resolve=>window.endLogin=resolve);
            if(args.service!=='deepwiki')throw new Error('Unexpected service');
            window.installed={installed:true,service:'deepwiki',inspectedTools:[{name:'read_wiki_structure',description:'Read structure',schemaBytes:200}],name:'deepwiki',displayName:'DeepWiki',folder:'/tmp/directory-service',
              enabled:true,issues:[],agents:[],skills:[],servers:[{id:'service:deepwiki',label:'deepwiki',transport:'http',enabled:true,destination:'https://mcp.deepwiki.com'}]};
            return window.installed;
          }
          if(command==='cancel_service'){window.endLogin?.(null);window.didCancel=true;return;}
          if(command==='install_package') {
            window.installed={installed:true,folder:'/tmp/fixture-installed',name:'sample',enabled:false,
              issues:[],agents:[],skills:args.mcp?[]:[{name:'brief',description:'Draft a brief',id:'sample:brief'}],
              servers:[{id:'sample:github',label:'github',transport:'http',enabled:true,destination:'https://example.test'}]};
            return window.installed;
          }
          if(command==='set_plugin_enabled' && window.installed?.folder===args.folder){window.installed.enabled=args.enabled;return;}
          if(command==='remove_plugin' && window.installed?.folder===args.folder){window.installed=null;return;}
          if(command==='list_plugins')return [...(window.galleryPlugins||[]),...(window.installed?[window.installed]:[]),...(window.personal ? [{folder:'/tmp/notes-test',enabled:true,name:'notes-test',skills:[{...window.personal,id:'personal:notes-test'}],agents:[],servers:[],issues:[]}] : []),{folder:'/tmp/plugin',name:window.galleryPlugins?'Project documentation':'Docs fixture',enabled:true,servers:[{id:'fixture:docs',label:'Docs',transport:'stdio',enabled:true,disabled_tools:JSON.parse(localStorage.getItem('fixture/disabled')||'[]')}],agents:[],skills:[],issues:[]}];
          if(command==='inspect_connector_tools')return window.sampleTools ?? [{name:'lookup',description:'Search docs.',schemaBytes:312}];
          if(command==='set_connector_tool_enabled'){localStorage.setItem('fixture/disabled',JSON.stringify(args.enabled?[]:[args.name]));return;}
          if(command==='source_icon')return null;
          if(command==='decide'){window.approvalDecision=args;return;}
          if(command==='detach_workspace'){
            localStorage.setItem('test/dock-session',JSON.stringify(args.session));
            const done=event=>{if(event.key==='test/dock-return'){window.removeEventListener('storage',done);args.closed.onmessage(null);}};
            window.addEventListener('storage',done);
            return;
          }
          if(command==='detached_workspace')return JSON.parse(localStorage.getItem('test/dock-session'));
          if(command==='dock_workspace'){localStorage.setItem('test/dock-return',String(Date.now()));return;}
          if(command==='dev_preview_status')return {url:origin+'/fixture-preview.html'+(args.sessionId==='b'.repeat(32)?'?right':''),phase:'running',logs:'Preview started in the session worktree.',error:null,report:window.previewReport??null};
          if(command==='dev_preview_profile')return null;
          if(command==='check_dev_preview'){
            window.previewCheckedPath=args.path;
            return window.previewReport={url:origin+args.path,viewports:[]};
          }
          if (args?.sessionId === worktreeChatId) {
            const worktree = sessionStorage.getItem('fixture/branch-worktree');
            if (command === 'create_code_worktree') {
              if (window.rejectWorktree) throw new Error('Git repository has no commits.');
              sessionStorage.setItem('fixture/branch-worktree', '/tmp/branch-worktree');
              return '/tmp/branch-worktree';
            }
            if (command === 'worktree_diff') return {workspace:worktree ?? '/tmp/example',base:'123abcd',
              target:'main',merged:worktree ? !!window.merged : null,branch:worktree ? 'codex/session-'+worktreeChatId : 'main',status:'',patch:''};
            if (command === 'run_turn') {
              window.branchTurns = (window.branchTurns ?? 0) + 1;
              if (!worktree) throw new Error('The task reached the runner before the worktree existed');
              args.events.onmessage({type:'response_started'});
              args.events.onmessage({type:'text',text:'Task ran in its worktree.'});
              args.events.onmessage({type:'turn_finished'});
              return {status:'saved',question:null,prepared:false,paused:false};
            }
          }
          if(command==='worktree_diff')return {workspace:'/tmp/worktree', base:args.sessionId==='b'.repeat(32)?'456beef':'123abcd',status:' M src/main.ts',patch:'diff --git a/src/main.ts b/src/main.ts\n--- a/src/main.ts\n+++ b/src/main.ts\n@@ -8 +8,2 @@\n-const old = 1;\n+const value = 2;\n+return value;\n@@ -15,0 +17 @@\n+return;\n'};
          if(command==='live_browser_surface'){
            if(args.surface) window.browserFrame=args.surface.frame;
            return null;
          }
          if(command==='save_skill_proposal'){
            if(args.draft.name==='notes-test' && !args.draft.target) window.personal=args.draft;
            (window.skillSaves??=[]).push(args.draft);
            if(args.draft.target) throw new Error('This skill has changed.');
            return;
          }
          if(command==='generate_title')return window.delayTitle
            ? new Promise(resolve=>{window.resolveTitle=resolve;}) : 'Artifact verification';
          if(command==='ask_code_side_chat') {
            window.sideRequests ??= [];
            window.sideRequests.push(args);
            return 'Side answer for the worktree';
          }
          if(command==='open_project') {
            if (args.path === '/tmp/neighbor-repo') window.workspaceSwitch = args;
            return args.path;
          }
          if(command==='delete_session') {window.removedChat=true;return;}
          if(command==='preview_artifact' && args.path.startsWith('poster-')){
            const i=Number(args.path[7])-1;
            const [paper,ink,accent]=[['#efe8d7','#182c26','#cd5032'],['#c9daf8','#182d54','#355ecb'],['#1b201d','#e4f2dc','#efbc5a'],['#eed1d9','#582844','#af2a68'],['#304d40','#e6e1ca','#91b890'],['#f5d875','#251f1b','#a04b29']][i];
            return {kind:'text',format:'html',content:`<style>
              body{background:${paper};color:${ink};font:20px system-ui;margin:6%;overflow:hidden}
              header,footer{display:flex;justify-content:space-between;font:600 26px monospace;letter-spacing:3px}
              h1{font:${i%2?'700 165px/1 system-ui':'italic 170px/1 Georgia'};letter-spacing:-.06em;margin:4% 0}
              section{display:flex;align-items:center;justify-content:center;height:470px;border-block:2px solid;margin-bottom:4%}
              i{width:205px;height:340px;transform:rotate(${i*25-30}deg);border-radius:${[50,10,100,35,0,50][i]}%;background:${accent};border:3px solid ${paper}}
              </style><header>FORM / 0${i+1}<span>STUDIES IN COLOR</span></header>
              <h1>Field Notes</h1><section>${'<i></i>'.repeat(5)}</section>
              <footer>DESIGN STUDIO<span>2026</span></footer>`};
          }
          if(command==='design_snapshot' && window.rebuilt)return '<main><h1>Rebuilt heading</h1></main>';
          if(command==='design_snapshot')return '<style>h1{color:navy}</style><main><h1>Rendered app</h1></main><script>window.injected=true</script>';
          if(command==='pick_attachments' && window.studioUpload) return [{id:'studio-brand',name:'brand.css'}];
          if(command==='save_visual_artifact' && args.title==='Design revision'){
            window.designCopy=args.content;return {project:'chat:'+args.sessionId,path:'revision.html'};
          }
          if(command==='preview_artifact' && args.path==='revision.html')return {kind:'text',format:'html',content:window.designCopy};
          if(command==='preview_artifact' && args.path==='studio.html') return {kind:'text',format:'html',content:'<h1>Studio fixture</h1>' +
            '<section style="height:12000px">First section</section><p>End of long page</p>'};
          if(command==='steer_turn' && (window.agentRequest || window.traceEvent)) {
            window.steeredPrompt=args.request.prompt;
            const steering={type:'input_steered',id:args.request.id};
            if (window.agentRequest) window.agentRequest.events.onmessage(steering);
            else window.traceEvent(steering);
            return true;
          }
          if(command==='stop_subagent') {
            assertAgent(args);
            return;
          }
          function assertAgent(args) {
            if (args.turnId !== window.agentRequest.request.id || args.sessionId !== window.agentRequest.sessionId)
              throw Error('Wrong session or turn');
            window.agentRequest.events.onmessage({type:'subagent_finished',id:args.agentId,outcome:'canceled',result:'Stopped by user'});
          }
          if(command==='run_turn') {
            if (args.request.prompt === 'Recent sessions fixture') {
              await new Promise(resolve => { (window.finishRecent ??= {})[args.sessionId] = resolve; });
              args.events.onmessage({type:'text',text:'Session finished.'});
              args.events.onmessage({type:'turn_finished'});
              return {status:'saved',question:null};
            }
            if(args.request.prompt==='Agents fixture'){
              window.agentRequest=args;
              args.events.onmessage({type:'context_usage',estimated:375,limit:1000});
              args.events.onmessage({type:'turn_usage',output_tokens:42});
              for (let i=1;i<=4;i++) {
                const id='explorer-'+i;
                args.events.onmessage({type:'subagent_started',id,parent_call_id:id,title:'Explore '+i,task:'Read marker '+i});
                args.events.onmessage({type:'subagent_activity',id,event:{type:'model_requested',round:1,model:args.connection.agentRoutes?.explorer?.model}});

                args.events.onmessage({type:'subagent_activity',id,event:{type:'tool_started',id:'read',name:'read_file',input:'{}'}});
              }
              await new Promise(resolve=>{window.finishAgents=resolve});
              for(let i=2;i<=4;i++)args.events.onmessage({type:'subagent_finished',id:'explorer-'+i,outcome:i===4?'failed':'complete',result:'Marker '+i});
              args.events.onmessage({type:'text',text:'Agents finished.'});
              args.events.onmessage({type:'turn_finished'});
              return {status:'saved',question:null};
            }
            if(args.request.prompt.startsWith('Explore six poster directions')){
              args.events.onmessage({type:'response_started'});
              for(let i=1;i<=6;i++)args.events.onmessage({type:'chat_artifact_available',path:'poster-'+i+'.html'});
              args.events.onmessage({type:'text',text:'Six directions are ready to compare.'});
              args.events.onmessage({type:'turn_finished'});
              return {status:'saved',question:null,prepared:false,paused:false};
            }
            if(args.request.prompt.startsWith('Update the interactive app')){
              window.rebuilt=args.request;
              args.events.onmessage({type:'response_started'});
              args.events.onmessage({type:'web_artifact_updated',path:'offline-tally.webapp.html'});
              args.events.onmessage({type:'text',text:'Rebuilt.'});
              args.events.onmessage({type:'turn_finished'});
              return {status:'saved',question:null,prepared:false,paused:false};
            }
            if(args.request.prompt.startsWith('Design test brief')){
              window.studioRequest=args.request;
              args.events.onmessage({type:'response_started'});
              args.events.onmessage({type:'chat_artifact_available',path:'studio.html'});
              args.events.onmessage({type:'text',text:'Design ready.'});
              args.events.onmessage({type:'turn_finished'});
              return {status:'saved',question:null,prepared:false,paused:false};
            }
            if (args.request.prompt.startsWith('Create install fixture')) {
              args.events.onmessage({type:'response_started'});
              args.events.onmessage({type:'chat_artifact_available',path:'offline-tally.webapp.html'});
              args.events.onmessage({type:'text',text:'Interactive app ready.'});
              args.events.onmessage({type:'turn_finished'});
              return {status:'saved',question:null,prepared:false,paused:false};
            }
            if (['Create preview fixture','Refine preview fixture','Open office fixture'].includes(args.request.prompt)) {
              if (args.request.prompt === 'Refine preview fixture') window.fixturePreviewText = 'Artifact refined in chat';
              args.events.onmessage({type:'response_started'});
              args.events.onmessage({type:'chat_artifact_available',path:args.request.prompt==='Open office fixture'?'sample.docx':'preview-states.txt'});
              args.events.onmessage({type:'text',text:'Artifact ready.'});
              args.events.onmessage({type:'turn_finished'});
              return {status:'saved',question:null,prepared:false,paused:false};
            }

            if (args.request.prompt === 'Check the selected repository') {
              args.events.onmessage({type:'workspace_selected',path:'/tmp/neighbor-repo'});
              args.events.onmessage({type:'response_started'});
              args.events.onmessage({type:'tool_started',id:'denied-read',name:'read_file',input:'{"path":"../other/AGENTS.md"}'});
              args.events.onmessage({type:'tool_finished',id:'denied-read',name:'read_file',status:'failed',result:'Use a project-relative file path outside .git.'});
              args.events.onmessage({type:'text',text:'Next step: confirm access. [Issue](https://tracker.example/issue/QA-73).'});
              args.events.onmessage({type:'turn_finished'});
              return {status:'saved',question:null,prepared:false,paused:false};
            }
            if (args.request.prompt === 'Inspect neighboring repository') {
              window.workspaceGuardRuns = (window.workspaceGuardRuns ?? 0) + 1;
              args.events.onmessage({type:'response_started'});
              args.events.onmessage({type:'text',text:'Choose the other repository to run its checks.'});
              args.events.onmessage({type:'workspace_switch_suggested',path:'/tmp/neighbor-repo'});
              args.events.onmessage({type:'turn_finished'});
              return {status:'saved',question:null,prepared:true,paused:false};
            }
            if (args.request.prompt === '/budget 600s\nПроверь бюджет' || args.request.prompt.startsWith('/budget 600s\nПродолжи актуальное поручение')) {
              const {events, request}=args;
              const paused = !request.continuation;
              window.budgetRequests ??= [];
              window.budgetRequests.push(request.prompt);
              if (paused) {
                events.onmessage({type:'model_progress',text:'Отчёт собран. Сверяю его с критериями.'});
                await new Promise(resolve=>{window.finishBudgetFixture=resolve;});
                events.onmessage({type:'budget_paused',reason:'time',next_step:'Сверить отчёт с критериями'});
              }
              events.onmessage({type:'response_started'});
              events.onmessage({type:'text',text:paused ? 'Бюджет исчерпан (служебная запись).\n\n- Подтверждено · отчёт собран\n- Осталось проверить · итоговые значения' : 'Проверка отчёта завершена.'});
              events.onmessage({type:'turn_finished'});
              return {status:'saved',question:null,prepared:false,paused};
            }
            if (['Verify the pause flow', 'Continue from here'].includes(args.request.prompt)) {
              const {events, request}=args;
              events.onmessage({type:'response_started'});
              const paused = request.prompt === 'Verify the pause flow';
              if (paused) {
                events.onmessage({type:'tool_started',id:'paused-read',name:'read_file',input:'{"path":"saved-evidence.md"}'});
                events.onmessage({type:'tool_finished',id:'paused-read',name:'read_file',status:'succeeded',result:'Saved evidence fixture'});
                events.onmessage({type:'external_action',id:'comment-fixture',issue:'QA-73',url:'https://tracker.example/issue/QA-73#focus=Comments-7-123.0-0'});
                await new Promise(resolve=>{window.finishExternalAction=resolve;});
              }
              events.onmessage({type:'text',text: paused ? 'Saved the evidence before pausing.' : 'Resumed from the saved evidence.'});
              events.onmessage({type:'turn_finished'});
              return {status:'saved',question:null,prepared:false,paused};
            }
            if (args.request.prompt.includes('Original project request (for shared context):')) {
              window.fixtureThreadRuns ??= [];
              window.fixtureThreadRuns.push(args.sessionId);
              args.events.onmessage({type:'text',text:'Task finished.'});
              args.events.onmessage({type:'artifact_available',path:'thread-result.md'});
              args.events.onmessage({type:'turn_finished'});
              return {status:'saved',question:null};
            }
            if (args.request.prompt === 'prepare the weekly release digest') {
              window.scheduledRequest = {sessionId: args.sessionId, request: args.request};
              window.fixtureScheduledJob = {session:args.sessionId,id:args.request.id,prompt:args.request.prompt,
                events:[{type:'turn_usage',output_tokens:42}],done:true,paused:false,answer:'Weekly release digest ready.'};
              args.events.onmessage({type:'turn_finished'});
              return {status:'detached'};
            }
            if ([ 'e'.repeat(32), 'f'.repeat(32) ].includes(args.sessionId)) {
              const {sessionId,request,connection,events}=args;
              events.onmessage({type:'context_usage',estimated:sessionId.startsWith('e')?250:750,limit:1000});
              window.splitRequests ??= [];
              window.splitRequests.push({sessionId,prompt:request.prompt,model:connection.model,background:request.background});
              events.onmessage({type:'response_started'});
              if (sessionId.startsWith('e')) {
                events.onmessage({type:'progress',text:'Проверка источников завершена.'});
                events.onmessage({type:'user_message',text:'Handoff read. Initial findings are available.'});
              }
              if (sessionId.startsWith('f')) events.onmessage({type:'approval_requested',id:77,permission:{title:'Review Beta operation',details:'Fixture approval'}});
              window.finishSplit ??= {};
              await new Promise(resolve=>{window.finishSplit[sessionId]=resolve;});
              if (sessionId.startsWith('f')) {
                window.betaAutoWorkspace = request.auto_workspace;
                events.onmessage({type:'workspace_selected',path:'/tmp/beta-next',reassigned:true});
              }
              if (sessionId.startsWith('f') && request.code_audit) {
                events.onmessage({type:'tool_started',id:'fixture-web',name:'web_read',input:JSON.stringify({url:'https://example.com'})});
                events.onmessage({type:'tool_finished',id:'fixture-web',name:'web_read',status:'succeeded',result:'Public source'});
                events.onmessage({type:'code_audit_started'});
                events.onmessage({type:'code_audit_finished',evidence:{coverage:'complete',file_count:0,files:[]}});
              }
              events.onmessage({type:'text',text:sessionId.startsWith('e') ? 'Alpha result' : 'Beta result'});
              if (sessionId.startsWith('e') && request.code_audit) {
                events.onmessage({type:'tool_started',id:'fixture-check',name:'run_check',input:JSON.stringify({executable:'npm',args:['test']})});
                events.onmessage({type:'tool_finished',id:'fixture-check',name:'run_check',status:'succeeded',result:'exit status: 0'});
                const browserCheck = (attempt, event) => events.onmessage({
                  type:'preview_scenario_activity',id:'audit-weather',attempt,event,
                });
                for (const [attempt, passed] of [[1,false],[2,true]]) {
                  browserCheck(attempt,{type:'started',title:'Weather lookup',viewport:'desktop',project:'/tmp/alpha-project',steps:['City search shows weather']});
                  browserCheck(attempt,{type:'step_finished',index:0,step:{passed,detail:'Fixture result',duration_ms:20,screenshot:null}});
                  browserCheck(attempt,{type:'finished',passed,error:passed?null:'Search failed'});
                }
                events.onmessage({type:'code_audit_started'});
                await new Promise(resolve=>{window.finishAudit=resolve;});
                events.onmessage({type:'code_audit_finished',evidence:{coverage:'complete',file_count:2,files:[
                  {path:'src/alpha.ts',change:'modified'},{path:'outside.txt',change:'added'},
                ]}});
              }
              events.onmessage({type:'turn_finished'});
              return {status:'saved',question:null};
            }
            if (args.request.decision?.id==='decision-fixture') {
              window.sentDecision=args.request;
              args.events.onmessage({type:'text',text:'Choice received.'});
              await new Promise(resolve=>{window.finishDecision=resolve;});
              args.events.onmessage({type:'turn_finished'});
              return {status:'saved',question:null};
            }
            window.sentReview={...args.request, sessionId:args.sessionId};
            args.events.onmessage({type:'response_started'});
            args.events.onmessage({type:'reasoning',text:'Checking source'});
            window.traceEvent=event=>args.events.onmessage(event);
            await new Promise(resolve=>{window.finishReview=resolve;});
            args.events.onmessage({type:'text',text:'Review received.'});
            args.events.onmessage({type:'turn_finished'});
            return {status:'saved',question:null};
          }
          if(command==='read_project_preview'){
            (window.previewReads??=[]).push(args);
            const html='<!doctype html><html><head><link rel="stylesheet" href="style.css"></head><body class="sample"><h1>Worktree HTML</h1><a href="https://example.test/">External</a><script>document.body.innerText="Scripts ran";<\/script></body></html>';
            const source=args.path==='src/report.pdf' ? pdf : args.path==='src/style.css' ? '.sample h1 { color: rgb(10, 20, 30) }' : html;
            return new TextEncoder().encode(source).buffer;
          }
          if(command==='open_project_in_editor'){
            (window.editorOpens??=[]).push(args);
            return;
          }
          if(command==='save_project_document'){
            window.lastSave=args;
            if(args.path==='src/main.ts') {
              const current=window.codeText??'const result = 42;\r\n';
              if(current!==args.original) return {status:'conflict',current};
              window.codeText=args.text;
            } else window.documentText=args.text;
            return {status:'saved'};
          }
          if(command==='provider_key_status') return !!window.routeKey;
          if(command==='set_provider_key') { window.routeKey=args.target; return; }
          if(command==='probe_model') {
            window.routeProbe=args.connection;
            return {streaming:true,tools:true,detail:'Test completed.'};
          }
          if(command==='list_model_profiles') return ['Everyday', 'Extended', 'Local', 'Fast', 'Deep'].map(name=>({
            id:name.toLowerCase(),name,model:name.toLowerCase()+'-fixture',contextWindow:32000,
            baseUrl:'http://127.0.0.1:11478/v1',apiKeyEnv:null,input:['text'],
            efforts:name==='Deep' ? ['low','medium','high'] : [],defaultEffort:name==='Deep' ? 'medium' : null,
          }));
          if(command==='list_project_attachments' && args.exactName) {
            window.fixtureExactSearch=args;
            return ['docs/missing-fixture.md'];
          }
          if(command==='list_project_attachments') return ['src/README.md','src/main.ts'].filter(path=>path.toLowerCase().includes(args.query.toLowerCase()));
          if(command==='browse_project' && args.path==='src/Dockerfile.dev')return {kind:'file',working_path:'/tmp/worktree',text:'FROM alpine:latest'};
          if(command==='browse_project' && args.path==='src/data.json')return {kind:'file',working_path:'/tmp/worktree',text:'{"price":42}'};
          if(command==='browse_project' && args.path==='src/report.md')return {kind:'file',working_path:'/tmp/worktree',text:'---\nname: sample\n---\n# Report\n\n| A | B |\n|---|---|\n| 1 | 2 |'};
          if(command==='browse_project') return args.path==='src/README.md' ? {kind:'file',working_path:'/tmp/worktree',text:window.documentText??'# Welcome'} : args.path==='src/main.ts' ? {kind:'file',working_path:'/tmp/worktree',text:window.codeText??'const result = 42;\r\n'} : {kind:'folder',entries:args.path ? [['Dockerfile.dev',false],['main.ts',false],['README.md',false],['data.json',false],['report.md',false],['report.html',false],['report.pdf',false],['very-long-source-file-name-that-should-stay-on-a-single-line.ts',false]] : [['src',true]]};
          if(command==='start_console') { (window.shellOwners ??= []).push(args.sessionId); window.shellStarts=(window.shellStarts||0)+1; return; }
          if(command==='close_console') { window.shellCloses=(window.shellCloses||0)+1; return; }
          if(command==='resize_console') { window.shellRows=args.rows; return; }
          throw Error('Unexpected '+command);
        }};
      },{origin,chatId,worktreeChatId,pdf:previewPdf(),optimizationReport});
      await page.goto(origin);
      if (process.env.ANNACODE_WORKBENCH_QA) {
        const {checkWorkbench} = await import('./workbench.mjs');
        await checkWorkbench(page,engine);
        continue;
      }
      if (process.env.ANNACODE_VOICE_QA) {
        const input = page.getByRole('textbox',{name:'Task'});
        const start = async () => {
          await page.getByRole('button',{name:'Voice dictation'}).click();
          await page.getByRole('button',{name:'Stop dictation'}).waitFor();
          return page.evaluate(() => window.voiceOptions);
        };
        await input.fill('Existing draft');
        await page.evaluate(() => { window.holdVoiceDownload = true; });
        await page.getByRole('button',{name:'Voice dictation'}).click();
        await page.waitForFunction(() => !!window.downloadId);
        await page.getByRole('button',{name:'Cancel dictation'}).click();
        await page.waitForFunction(() => !window.holdVoiceDownload);
        assert.equal(await page.evaluate(() => window.voiceOptions), undefined);
        assert.equal((await start()).engine, 'whisper');
        await page.getByRole('button',{name:'Discard dictation'}).click();
        assert.equal(await input.inputValue(), 'Existing draft');
        await page.locator('.sidebar-account-trigger').click();
        await page.getByRole('menuitem',{name:/Settings/}).click();
        const dialog = page.getByRole('dialog',{name:'Settings'});
        await dialog.getByRole('button',{name:'Composer',exact:true}).click();
        await dialog.getByRole('combobox',{name:'Dictation engine'}).click();
        await page.getByRole('option',{name:/TinyASR/}).click();
        await dialog.getByRole('button',{name:'Close dialog'}).click();
        await page.evaluate(() => sessionStorage.setItem('fixture/voice-project', 'yes'));
        await page.reload();
        await input.fill('Draft');
        const options = await start();
        assert.equal(options.engine,'tiny');
        assert.equal(options.language,'auto');
        assert.ok(options.context.every(name => !name.includes('/')));
        await page.evaluate(() => window.extendFixtureVoice('Revised text'));
        await page.getByRole('button',{name:'Stop dictation'}).click();
        await page.getByRole('button',{name:'Voice dictation'}).waitFor();
        assert.equal(await input.inputValue(),'Draft Revised text');
        await start();
        await page.evaluate(() => { window.fixtureVoiceText = ''; });
        await page.getByRole('button',{name:'Send',exact:true}).click();
        await page.getByText(/Only a partial transcript/).waitFor();
        assert.equal(await input.inputValue(),'Draft Revised text Live dictated words');
        await page.setViewportSize({width:980,height:700});
        await page.evaluate(() => document.documentElement.dataset.theme = 'dark');
        await start();
        await page.getByRole('button',{name:'Stop dictation'}).focus();
        await page.keyboard.press('Escape');
        await page.getByRole('button',{name:'Voice dictation'}).waitFor();
        assert.equal(await input.inputValue(),'Draft Revised text Live dictated words');
        await page.evaluate(() => { window.delayDiscard = true; });
        const beforeMove = await start();
        assert.ok(beforeMove.context.includes('example'));
        await page.locator('.composer-project-button').click();
        await page.getByRole('dialog',{name:'Change project'}).getByText('OrchardClient',{exact:true}).first().click();
        await page.waitForFunction(() => !!window.staleVoice);
        await page.evaluate(() => window.staleVoice('Late transcript from former project'));
        await page.getByRole('button',{name:'Voice dictation'}).waitFor();
        assert.equal(await input.inputValue(),'Draft Revised text Live dictated words');
        assert.deepEqual((await start()).context, ['OrchardClient']);
        await page.getByRole('button',{name:'Discard dictation'}).click();
        console.log(engine, 'dictation settings, restart, download cancel, replacement, partial and project scope passed');
        continue;
      }
      if (process.env.ANNACODE_PERF_QA) {
        const { measureWorkspace } = await import('./workspace-performance.mjs');
        await measureWorkspace(page, engine);
        continue;
      }
      if (process.env.ANNACODE_CHAT_SURFACES_QA) {
        await page.evaluate(()=>{
          const state=JSON.parse(localStorage.getItem('agent-harness/workbench/v1'));
          const chat=state.chats.find(item=>item.id===state.active);
          const trace=chat.entries.find(e=>e.id==='coffee-trace');
          const source=trace.steps.find(step=>step.name==='web_read');
          Object.assign(chat,{mode:'chat',folder:null,worktree:null,title:'Coffee research',entries:[
            {id:'request',kind:'user',text:'Research the price of coffee in 2026'},
            {...trace,duration:459000,steps:[source,{...source,id:'duplicate'},{...source,id:'failed',status:'failed',result:'{"url":"https://example.com/failed","content":"failed"}'}]},
            {id:'report',kind:'agent',text:'The coffee price report is ready.',complete:true},
            {id:'file',kind:'artifact',file:{project:'/tmp',path:'Coffee prices.docx'}}
          ]});
          sessionStorage.setItem('fixture/workbench-restore',JSON.stringify(state));
        });
        await page.reload();
        const summary=page.locator('.research-summary');
        await summary.getByText('Some sources unavailable · 1 source · 7m 39s').waitFor();
        await summary.getByRole('button').click();
        await summary.getByRole('link',{name:'example.com/docs'}).waitFor();
        assert.equal(await summary.getByRole('link').count(),1);
        await summary.getByRole('button').click();
        await page.locator('.chat-item[aria-current] .chat-pictogram svg').waitFor();
        await page.getByRole('button',{name:'Preview Coffee prices.docx'}).waitFor();
        await page.evaluate(()=>{
          const state=JSON.parse(localStorage.getItem('agent-harness/workbench/v1'));
          const options=[{label:'First',detail:'First option'},{label:'Second',detail:'Second option'}];
          sessionStorage.setItem('fixture/questions',JSON.stringify({[state.active]:{
            id:'decision-fixture',prompt:'Which format?',recommendation:0,options,
            followups:[{prompt:'Which language?',recommendation:0,options}]
          }}));
        });
        await page.reload();
        const panel=page.locator('.composer-decision');
        await panel.getByText('A',{exact:true}).waitFor();
        await page.locator('.composer textarea').first().waitFor();
        for (const theme of ['light','dark']) {
          await page.evaluate(value=>document.documentElement.dataset.theme=value,theme);
          await page.evaluate(()=>Promise.all(document.getAnimations().filter(a=>a instanceof CSSTransition).map(a=>a.finished.catch(()=>{}))));
          if(process.env.ANNACODE_QA_SCREENSHOTS) await page.screenshot({path:process.env.ANNACODE_QA_SCREENSHOTS+'/'+engine+'-chat-'+theme+'.png'});
        }
        await panel.press('b');
        assert.equal(await panel.locator('.decision-row[aria-pressed=true] .decision-number').textContent(),'B');
        assert.equal(await page.evaluate(()=>window.sentDecision),undefined);
        await panel.press('1');
        assert.equal(await panel.locator('.decision-row[aria-pressed=true] .decision-number').textContent(),'A');
        await panel.press('2');
        assert.equal(await panel.getByRole('button',{name:'Second',exact:true}).getAttribute('aria-pressed'),'true');
        await panel.press('Meta+Enter');
        await panel.getByText('2 of 2').waitFor();
        assert.equal(await page.evaluate(()=>window.sentDecision),undefined);
        await panel.getByRole('textbox').fill('English');
        await panel.getByRole('textbox').press('Enter');
        await page.waitForFunction(()=>window.sentDecision);
        assert.equal(await page.evaluate(()=>window.sentDecision.prompt),'1. Second\n2. English');
        console.log(engine,'Chat surfaces passed');
        continue;
      }
      if (process.env.ANNACODE_SIDEBAR_QA) {
        await checkChatSidebar(page, engine);
        console.log(engine, 'Chat sidebar passed');
        continue;
      }
      if (process.env.ANNACODE_RECENTS_QA) {
        await checkRecentSessions(page);
        console.log(engine, 'Recent sessions passed');
        continue;
      }
      if (process.env.ANNACODE_CONNECT_QA) {
        await page.evaluate(()=>{
          const key='agent-harness/workbench/v1';
          const state=JSON.parse(localStorage.getItem(key));
          for(const chat of state.chats) { delete chat.folder; delete chat.worktree; chat.entries=[]; }
          localStorage.setItem(key,JSON.stringify(state));
        });
        await page.reload();
        const composer = page.getByRole('form',{name:'Send a task'});
        const input = composer.getByRole('textbox',{name:'Task'});
        await input.fill('установи context 7 глобально');
        await input.press('Enter');
        const dialog=page.getByRole('dialog',{name:'Подключить Context7?'});
        await dialog.waitFor();
        assert.equal(await dialog.getByRole('link').getAttribute('href'),'https://github.com/upstash/context7');
        assert.equal(await page.evaluate(()=>window.connectionAttempts),undefined);
        await dialog.getByRole('button',{name:'Отмена'}).click();
        await dialog.waitFor({state:'hidden'});
        assert.equal(await input.inputValue(),'установи context 7 глобально');
        await input.press('Enter');
        await dialog.getByRole('button',{name:'Подключить',exact:true}).click();
        await page.getByText(/Context7 подключён для всех проектов/).waitFor();
        await input.fill('install Context7 globally');
        await input.press('Enter');
        const english=page.getByRole('dialog',{name:'Connect Context7?'});
        await english.getByRole('button',{name:'Connect',exact:true}).click();
        await english.getByText(/Already configured/).waitFor();
        assert.equal(await page.evaluate(()=>window.connectionAttempts),1);
        await english.getByRole('button',{name:'Cancel'}).click();
        await input.fill('подключи https://github.com/upstash/context7');
        await input.press('Enter');
        await dialog.getByRole('button',{name:'Отмена'}).click();
        await input.fill('установи mcp docs из github');
        await input.press('Enter');
        const git=page.getByRole('dialog',{name:'Установка из GitHub'});
        await git.getByText('example/docs',{exact:true}).click();
        assert.equal(await page.evaluate(()=>window.searchTerm),'docs mcp');
        await git.getByText('packages/docs/server.json').click();
        await git.getByText('npx example@1.2.3').waitFor();
        await git.getByRole('button',{name:'Отмена'}).click();
        assert.equal(await page.evaluate(()=>window.githubInstall),undefined);
        assert.equal(await input.inputValue(),'установи mcp docs из github');
        await input.fill('install https://github.com/example/docs/tree/main/skills/design?utm_source=chat globally');
        await input.press('Enter');
        const review=page.getByRole('dialog',{name:'Install from GitHub'});
        const enable=review.getByRole('button',{name:'Install and enable'});
        await enable.waitFor();
        assert.deepEqual(await page.evaluate(()=>window.repoRequest),{repo:'example/docs',revision:'main'});
        assert.equal(await review.getByRole('link').getAttribute('href'),'https://github.com/example/docs/blob/'+'a'.repeat(40)+'/skills/design/SKILL.md');
        await enable.click();
        await page.getByText(/Available across AnnaCode projects/).waitFor();
        assert.deepEqual(await page.evaluate(()=>window.githubInstall),{source:{repo:'example/docs',sha:'a'.repeat(40),path:'skills/design/SKILL.md'},hash:'review-skill'});
        await input.fill('установи example/docs');
        await input.press('Enter');
        await git.getByText('skills/design/SKILL.md',{exact:true}).click();
        await git.getByRole('button',{name:'Установить и включить'}).waitFor();
        await git.getByRole('button',{name:'Отмена'}).click();
        await page.evaluate(()=>{ window.repoRequest=null; window.searchTerm=null; });
        await input.fill('add src/main.ts');
        await input.press('Enter');
        await page.getByText('add src/main.ts',{exact:true}).first().waitFor();
        assert.deepEqual(await page.evaluate(()=>[window.repoRequest,window.searchTerm]),[null,null]);
        console.log(engine+' connector and GitHub review passed');
        continue;
      }
      if (process.env.ANNACODE_EXTENSION_QA) {
        const composer = page.getByRole('form',{name:'Send a task'});
        const ru = engine === 'WebKit';
        await composer.getByRole('textbox',{name:'Task'}).fill(ru ? 'Проверь документацию проекта' : 'Check the project documentation');
        await composer.getByRole('button',{name:'Send',exact:true}).click();
        await page.waitForFunction(()=>!!window.traceEvent);
        const send = event => page.evaluate(value=>window.traceEvent(value),event);
        const start = (id,name,params) => send({type:'tool_started',id,name,input:JSON.stringify(params)});
        const end = (id,name,status='succeeded') => send({type:'tool_finished',id,name,status,result:'{}'});
        const phase = page.locator('[data-live-turn-phase]').last();
        const wait = label => page.waitForFunction(value=>document.querySelector('[data-live-turn-phase]')?.title===value,label);
        await start('1','read_skill',{id:'personal:never-loaded'});
        await wait(ru?'Загружаю навык never-loaded…':'Loading skill never-loaded…');
        await end('1','read_skill','failed');
        await send({type:'reasoning',text:'Checking'});
        await wait(ru?'Думаю…':'Thinking…');
        assert.equal(await phase.locator('.chat-context-chip').count(),0);
        await start('2','read_skill',{id:'docs-0123456789ab:frontend-design'});
        await end('2','read_skill');
        await send({type:'reasoning',text:'Reviewing'});
        await phase.getByText('frontend-design',{exact:true}).waitFor();
        await start('3','mcp_tools',{server:'context7-0123456789ab:context7'});
        await wait(ru?'Проверяю инструменты Context7…':'Checking tools in Context7…');
        await end('3','mcp_tools');
        await start('4','mcp_call',{server:'context7-0123456789ab:context7',name:'query-docs',arguments:{text:'confidential'.repeat(1400)}});
        await wait(ru?'Использую Context7…':'Using Context7…');
        assert.doesNotMatch(await phase.innerText(),/confidential|0123456789ab/);
        await phase.getByText('frontend-design',{exact:true}).waitFor();
        if (process.env.ANNACODE_QA_SCREENSHOTS) {
          await page.waitForTimeout(350);
          await page.screenshot({path:process.env.ANNACODE_QA_SCREENSHOTS+'/'+engine+'-status.png'});
        }
        await end('4','mcp_call');
        await send({type:'reasoning',text:'Check another source'});
        await wait(ru?'Думаю…':'Thinking…');
        await send({type:'subagent_started',id:'child',parent_call_id:'parent',title:'Verify',task:'Look up docs'});
        await send({type:'subagent_activity',id:'child',event:{type:'tool_started',id:'sub',name:'mcp_call',input:'{"server":"local:github"}'}});
        await wait(ru?'Использую GitHub…':'Using GitHub…');
        await page.locator('.agent-now').filter({hasText:'GitHub'}).waitFor();
        await send({type:'subagent_finished',id:'child',outcome:'complete',result:'done'});
        await page.evaluate(()=>window.finishReview());
        await phase.waitFor({state:'hidden'});
        await page.getByRole('group',{name:'Skills read during this turn'}).getByText('frontend-design').waitFor();
        console.log(engine+' extension activity passed');
        continue;
      }
      if (process.env.ANNACODE_CONFLICT_QA) {
        const composer = page.getByRole('form',{name:'Send a task'});
        const input = composer.getByRole('textbox',{name:'Task'});
        await input.fill('Сохрани черновик');
        await composer.getByRole('button',{name:'Send',exact:true}).click();
        await page.waitForFunction(()=>window.traceEvent !== undefined);
        const draft = 'Черновик '.repeat(1600) + '<b>конец</b>';
        await page.evaluate(text=>{
          const name='mcp_call';
          const input=JSON.stringify({name:'store_file',arguments:{path:'/weekly/note.txt',text}});
          for (const id of ['unknown','conflict']) {
            window.traceEvent({type:'tool_started',id,name,input});
            window.traceEvent({type:'tool_finished',id,name,status:id==='unknown'?'outcome_unknown':'failed',
              result:'Tool error: Remote version conflict. The connector rejected the write. Keep the draft, read the current file and ask before reconciling changes.\nDestination: "/weekly/note.txt"'});
          }
          window.finishReview();
        },draft);
        const card=page.locator('.file-conflict');
        await card.getByText('Файл изменился. Запись отклонена').waitFor();
        assert.equal(await card.count(),1);
        assert.equal(await card.locator('code').textContent(),'/weekly/note.txt');
        await card.locator('summary').click();
        assert.equal(await card.locator('pre').textContent(),draft);
        assert.equal(await card.locator('pre b').count(),0);
        await page.evaluate(()=>Object.defineProperty(navigator,'clipboard',{value:{writeText:async text=>{window.savedText=text}}}));
        await card.getByRole('button',{name:'Скопировать черновик'}).click();
        assert.equal(await page.evaluate(()=>window.savedText),draft);
        await page.waitForFunction(()=>localStorage.getItem('agent-harness/workbench/v1')?.includes('Review received.'));
        await page.reload();
        await card.locator('summary').click();
        assert.equal(await card.locator('pre').textContent(),draft);
        console.log(engine,'remote conflict draft passed');
        continue;
      }
      if (process.env.ANNACODE_AGENTS_QA) {
      await page.evaluate(()=>{
        const fixture=(letter,title,project)=>({id:letter.repeat(32),mode:'code',title,folder:'/tmp/'+project,
          renamed:true,greeting:0,prompt:'',preset:'custom',connection:{baseUrl:'http://127.0.0.1:11478/v1',model:project},
          entries:[{id:letter,kind:'user',text:'Previous '+title}]});
        const one=fixture('e','Alpha session','alpha-project');
        const two=fixture('f','Beta session','beta-project');
        two.entries.push({id:'legacy-artifact-audit',kind:'code-audit',at:Number.MAX_SAFE_INTEGER,status:'complete',
          report:{rows:[{label:'Workspace comparison unavailable',status:'unknown',details:[]},
            {label:'Artifact checks',status:'observed',details:['passed · weather-clock.html · read back']}],
            summary:'Evidence collected',tasks:[],skills:[]}});

        sessionStorage.setItem('fixture/split-state',JSON.stringify({active:one.id,chats:[one,two]}));
      });
      await page.setViewportSize({width:1440,height:900});
      await page.reload();
      const actions=page.locator('.workspace-toolbar .header-actions');
      await actions.getByRole('button',{name:'Workspace panels'}).waitFor();
      assert.equal(await actions.getByRole('button',{name:'GEPA / HALO report',exact:true}).count(),0);
      await actions.getByRole('button',{name:'Workspace panels'}).evaluate(button=>button.click());
      await page.getByRole('menuitem',{name:'Split-screen…',exact:true}).click();
      const chooser=page.getByRole('dialog',{name:'Open in Split-screen'});
      await chooser.getByRole('textbox',{name:'Find a Code session'}).fill('beta-project');
      await chooser.getByRole('button',{name:/Beta session/}).click();
      const split=page.getByRole('main',{name:'Code Split-screen'});
      const alpha=split.getByRole('region',{name:'Code session Alpha session'});
      const beta=split.getByRole('region',{name:'Code session Beta session'});
      await alpha.getByText('Previous Alpha session').waitFor();
      await beta.getByText('Previous Beta session').waitFor();
      const alphaInput=alpha.getByRole('textbox',{name:'Task'});
      const betaInput=beta.getByRole('textbox',{name:'Task'});

        await alphaInput.fill('Запусти сабагентов');
        await alpha.getByText('Выбрать модели для сабагентов').waitFor();
        if (process.env.AGENT_CAPTURE) await page.screenshot({path:'/tmp/routing-tip-'+engine+'.png'});
        await alphaInput.fill('/parallel\nRead two files');
        await alpha.locator('.agent-routing-tip button').first().click();
        const routing = page.getByRole('dialog',{name:'Settings'});
        await routing.getByText('Model routing').waitFor();
        const explorer = routing.locator('.setting-row').filter({hasText:'Explorer'}).getByRole('combobox');
        await explorer.click();
        await page.getByRole('option',{name:'Fast',exact:true}).click();
        await routing.getByPlaceholder('Paste an API key').fill('fixture-key');
        await routing.getByRole('button',{name:'Save key'}).click();
        await routing.getByPlaceholder('Saved in Keychain').waitFor();
        await routing.getByRole('button',{name:'Test connection'}).click();
        await routing.getByText('Tools work').waitFor();
        assert.deepEqual(await page.evaluate(()=>window.routeKey),{kind:'custom',baseUrl:'http://127.0.0.1:11478/v1'});
        assert.equal(await page.evaluate(()=>window.routeProbe.model),'fast-fixture');
        if (process.env.AGENT_CAPTURE) {
          await page.screenshot({path:'/tmp/routing-'+engine+'.png'});
          await page.evaluate(()=>document.documentElement.dataset.theme='dark');
          await page.screenshot({path:'/tmp/routing-dark-'+engine+'.png'});
          await page.evaluate(()=>document.documentElement.dataset.theme='light');
        }
        await page.keyboard.press('Escape');
        await routing.waitFor({state:'hidden'});
        await alphaInput.fill('Agents fixture');
        await alpha.getByRole('button',{name:'Send',exact:true}).click();
        await actions.getByRole('button',{name:'Workspace panels'}).click();
        await page.getByRole('menuitemcheckbox',{name:'Agents',exact:true}).click();
        const panel = page.getByRole('complementary',{name:'Agents'});
        await panel.getByText('4 running').waitFor();
        const recents = page.locator('[id$="-recent"]');
        assert.match(await recents.first().textContent(), /Alpha session/);
        await page.keyboard.press('Meta+k');
        const palette = page.getByRole('dialog',{name:'Search workspace'});
        await palette.waitFor();
        if (process.env.ANNACODE_QA_SCREENSHOTS) {
          await page.waitForTimeout(300);
          await page.screenshot({path:process.env.ANNACODE_QA_SCREENSHOTS+'/'+engine+'-recents.png'});
        }
        assert.match(await palette.getByRole('option').first().textContent(), /Alpha session/);
        await page.keyboard.press('Escape');
        const routed = await page.evaluate(()=>window.agentRequest.connection);
        assert.equal(routed.model,'alpha-project');
        assert.ok(!JSON.stringify(routed).includes('fixture-key'));
        assert.deepEqual(routed.agentRoutes,{explorer:{profileId:'fast',baseUrl:'http://127.0.0.1:11478/v1',model:'fast-fixture'}});
        assert.equal(await alpha.locator('.agent-routing-tip').count(),0);
        await panel.getByText('fast-fixture',{exact:false}).first().waitFor();
        await panel.getByRole('button',{name:'Agent routing'}).click();
        await routing.getByText(/Changes apply on the next turn/).waitFor();
        await routing.getByRole('button',{name:'Reset all to Inherit'}).click();
        await page.keyboard.press('Escape');
        await routing.waitFor({state:'hidden'});
        await alpha.getByRole('button',{name:'Dismiss routing tip'}).click();
        assert.equal(await alpha.locator('.agent-routing-tip').count(),0);
        assert.equal(await panel.locator('.metric-missing').count(),2);
        const report = (i,cost) => page.evaluate(([i,cost])=>window.agentRequest.events.onmessage({
          type:'subagent_activity',id:'explorer-'+i,event:{type:'usage',tokens:1000,cost,context_percent:3}
        }),[i,cost]);
        await report(1,0);
        await panel.locator('.agent-stats strong').filter({hasText:'≈$0.00'}).waitFor();
        assert.equal(await panel.getByText('Partial · 1/4').count(),2);
        for (let i=2;i<=4;i++) await report(i,i===4 ? 0.04 : 0.02);
        await panel.getByText('≈$0.08',{exact:true}).waitFor();
        await panel.getByText('Collapse',{exact:true}).click();
        await panel.getByText('Expand',{exact:true}).click();
        await alpha.getByText('4 agents launched').waitFor();
        await alpha.getByRole('button',{name:'Open Agents · 0 of 4 successful'}).click();
        await page.evaluate(()=>document.documentElement.dataset.theme='dark');
        if(process.env.AGENT_CAPTURE) await page.screenshot({path:'/tmp/ann16-'+engine+'.png'});
        const progress=alpha.locator('.agent-progress');
        assert.equal(await alpha.locator('.agent-task[data-state=active]').count(),4);
        await progress.locator('.agent-totals').filter({hasText:'4 tasks running'}).waitFor();
        if (process.env.ANNACODE_QA_SCREENSHOTS) await page.screenshot({path:process.env.ANNACODE_QA_SCREENSHOTS+'/'+engine+'-tasks.png'});
        const field=alpha.locator('.composer');
        assert.equal((await progress.boundingBox()).width,(await field.boundingBox()).width);
        assert.ok((await progress.locator('.agent-track').boundingBox()).height<=15);
        assert.match(await alphaInput.getAttribute('placeholder'),/↵ to queue · ⌘↵ to send now/);
        const stopBox = await alpha.locator('.code-send .send').boundingBox();
        assert.equal(stopBox.width,stopBox.height);
        await alpha.locator('.context-meter').click();
        const usagePanel = page.getByRole('complementary',{name:'Session usage'});
        await usagePanel.getByText('38% used').waitFor();
        await usagePanel.getByText('42',{exact:true}).waitFor();
        assert.match(await usagePanel.getByText('read_file').locator('..').innerText(),/4/);
        await betaInput.focus();
        await usagePanel.getByText('Beta session',{exact:true}).waitFor();
        assert.equal(await usagePanel.getByText('read_file').count(),0);
        await usagePanel.getByLabel('Close session usage').click();
        await alphaInput.fill('For later');
        await alphaInput.press('Enter');
        const queue=alpha.getByRole('region',{name:'Queued messages'});
        await queue.getByText('For later',{exact:true}).waitFor();
        await alphaInput.fill('Change this step');
        await alphaInput.press('Meta+Enter');
        await page.waitForFunction(()=>window.steeredPrompt==='Change this step');
        await queue.getByText('For later',{exact:true}).waitFor();
        assert.equal(await queue.locator('li').count(),1);
        await queue.getByRole('button',{name:'Remove queued message'}).click();
        await panel.getByText('Explore 1',{exact:true}).click();
        await panel.getByText('Read marker 1').waitFor();
        await panel.getByRole('button',{name:'Stop Explore 1'}).click();
        await panel.getByText('3 running').waitFor();
        await betaInput.focus();
        await panel.getByText('0 running').waitFor();
        assert.equal(await panel.locator('.agent-item').count(),0);
        await alphaInput.focus();
        await panel.getByText('3 running').waitFor();
        await page.evaluate(()=>window.finishAgents());
        await panel.getByText('Marker 2',{exact:true}).waitFor({state:'attached'});
        await progress.waitFor({state:'detached'});
        assert.doesNotMatch(await alphaInput.getAttribute('placeholder'),/to queue/);
        await panel.getByText('Error',{exact:true}).waitFor();
        await panel.getByText('Stopped',{exact:true}).waitFor();
        const finishedArrow=panel.locator('.agent-finished > summary svg');
        const helpArrow=panel.locator('.agent-help > summary svg');
        assert.equal((await finishedArrow.boundingBox()).x,(await helpArrow.boundingBox()).x);
        await panel.locator('.agent-help > summary').click();
        await panel.locator('.agent-help p').getByText('/parallel',{exact:true}).waitFor();
        const rootSize=page.locator('html');
        assert.equal(await rootSize.getAttribute('data-agent-size'),'compact');
        const row=panel.locator('.agent-summary').first();
        const compactHeight=(await row.boundingBox()).height;
        await rootSize.evaluate(el=>el.dataset.agentSize='large');
        assert.ok((await row.boundingBox()).height>compactHeight);
        await rootSize.evaluate(el=>el.dataset.agentSize='compact');
        await page.waitForFunction(()=>JSON.parse(localStorage.getItem('agent-harness/workbench/v1')).chats
          .some(chat=>chat.entries.some(entry=>entry.text==='Agents finished.')));
        await page.reload();
        await actions.getByRole('button',{name:'Workspace panels'}).click();
        await page.getByRole('menuitemcheckbox',{name:'Agents',exact:true}).click();
        await panel.getByText('Finished · 4').waitFor();
        await panel.getByText('0 running').waitFor();
        await page.evaluate(()=>{
          const state=JSON.parse(localStorage.getItem('agent-harness/workbench/v1'));
          const chat=state.chats.find(item=>item.id===state.active);
          chat.entries.push({id:'long',kind:'agent-message',text:'Long session history.\n\n'.repeat(90)});
          sessionStorage.setItem('fixture/split-state',JSON.stringify({active:chat.id,chats:[chat]}));
          sessionStorage.setItem('fixture/questions',JSON.stringify({[chat.id]:{
            id:'decision-fixture',prompt:'Which format?',recommendation:0,
            options:[{label:'Markdown',detail:'Editable'},{label:'PDF',detail:'Print ready'}]
          }}));
        });
        await page.reload();
        const pending = page.locator('.composer-decision');
        await pending.getByLabel('Reply later').click();
        await page.locator('.transcript').first().evaluate(el=>el.scrollTop=0);
        await page.getByRole('button',{name:'Needs your input'}).click();
        await pending.getByRole('button',{name:'Markdown',exact:true}).waitFor();
        assert.equal(await page.evaluate(()=>window.sentDecision),undefined);
        console.log(engine,'Agents passed');
        continue;
      }
      if (process.env.ANNACODE_SWITCH_QA) {
        await page.evaluate(() => {
          const saved=JSON.parse(localStorage.getItem('agent-harness/workbench/v1'));
          const chats=Array.from({length:40},(_,i)=>({...saved.chats[0],id:'perf-'+i,title:'Bench '+i,mode:'chat',folder:null,worktree:undefined,updatedAt:Date.now()-i,
            entries:Array.from({length:80},(_,j)=>({id:i+'-'+j,kind:j%2?'agent-message':'user',text:'Turn '+i+' '+j+' **summary** '+('A detailed reply. '.repeat(24))}))}));
          sessionStorage.setItem('fixture/workbench-restore',JSON.stringify({active:chats[0].id,chats}));
        });
        await page.reload();
        await page.locator('.sidebar').getByText('Bench 1',{exact:true}).first().waitFor();
        const times=[];
        for(let i=0;i<10;i++){
          const n=1-i%2;
          const row=page.locator('.sidebar').getByText('Bench '+n,{exact:true}).first();
          await row.evaluate(el=>{window.start=performance.now();el.click()});
          await page.locator('.transcript').getByText('Turn '+n+' 79 ',{exact:false}).first().waitFor({state:'attached'});
          times.push(await page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>resolve(Math.round(performance.now()-window.start))))));
        }
        const older=page.locator('.transcript').getByText('Turn 0 0 ',{exact:false});
        assert.equal(await older.count(), 0);
        await page.locator('.transcript').evaluate(el=>el.dispatchEvent(new Event('reveal-history')));
        await older.first().waitFor({state:'attached'});
        assert.ok(await page.locator('.transcript').evaluate(el=>el.scrollHeight-el.scrollTop-el.clientHeight < 4));
        console.log(engine,times);
        continue;
      }
      if (process.env.ANNACODE_WORKTREE_QA === '1') {
        await page.evaluate(id => {
          const key = 'agent-harness/workbench/v1';
          const saved = JSON.parse(localStorage.getItem(key));
          sessionStorage.setItem('fixture/workbench-restore', JSON.stringify({
            ...saved, active:id,
            chats:[{...saved.chats[0],id,title:'Branch fixture',worktree:undefined,entries:[],prompt:''}],
          }));
        },worktreeChatId);
        await page.reload();
        const composer = page.getByRole('form',{name:'Send a task'});
        await composer.getByText('main',{exact:true}).waitFor();
        const choice = composer.getByRole('checkbox',{name:'Use Git worktree'});
        await choice.check();
        await page.reload();
        assert.equal(await choice.isChecked(),true);
        const input = composer.locator('textarea').first();
        await input.fill('Edit the cache in this worktree.');
        await page.evaluate(() => { window.rejectWorktree = true; });
        await input.press('Enter');
        await page.getByRole('alert').filter({hasText:'Could not create the Git worktree'}).waitFor();
        assert.equal(await input.inputValue(),'Edit the cache in this worktree.');
        assert.equal(await page.evaluate(() => window.branchTurns),undefined);
        await page.evaluate(() => { window.rejectWorktree = false; });
        await input.press('Enter');
        await page.getByText('Task ran in its worktree.',{exact:true}).waitFor();
        const branch = composer.getByText('codex/session-'+worktreeChatId,{exact:true});
        await branch.waitFor();
        assert.equal(await page.evaluate(() => window.branchTurns),1);
        await page.reload();
        await branch.waitFor();
        assert.equal(await choice.count(),0);
        await composer.getByText('Open',{exact:true}).waitFor();
        await page.evaluate(()=>{window.merged=true});
        await branch.click();
        await composer.getByText('Merged',{exact:true}).waitFor();
        await page.getByText('No Git changes.',{exact:true}).waitFor();
        console.log(engine+' worktree checkbox, error recovery, launch order and branch persistence passed');
        continue;
      }
      if (process.env.ANNACODE_SURFACES_QA) {
        const snap = async name => {
          if (!process.env.ANNACODE_QA_SCREENSHOTS) return;
          await page.waitForTimeout(300);
          await page.screenshot({path:process.env.ANNACODE_QA_SCREENSHOTS+'/'+engine+'-'+name+'.png'});
        };
        const click = (node,name) => node.getByRole('button',{name,exact:true}).click();
        await click(page,'Chat mode');
        const nav = page.getByRole('navigation',{name:'Chat shortcuts'});
        await page.locator('.sidebar-account-trigger').click();
        await snap('account');
        await page.getByRole('menuitem',{name:/Settings/}).click();
        const dialog = page.getByRole('dialog',{name:'Settings'});
        await click(dialog,'Assistant');
        await dialog.getByRole('textbox',{name:'Work emails'}).fill('Concise');
        await click(dialog,'Personal emails');
        await dialog.getByRole('textbox',{name:'Personal emails'}).fill('Friendly');
        await click(dialog,'Work emails');
        assert.equal(await dialog.getByRole('textbox',{name:'Work emails'}).inputValue(),'Concise');
        await snap('assistant');
        await click(dialog,'Usage');
        await dialog.getByText('Local snapshot',{exact:false}).waitFor();
        await snap('usage');
        await dialog.getByRole('combobox',{name:'Model'}).click();
        await page.getByRole('option',{name:/Test model/}).click();
        await dialog.getByRole('combobox',{name:'Session type'}).click();
        await page.getByRole('option',{name:'Chat',exact:true}).click();
        await dialog.getByText('All models',{exact:true}).last().waitFor();
        await page.evaluate(()=>{
          document.documentElement.dataset.theme='dark';
          window.galleryPlugins=['GitHub','Notion','Linear','Figma','weekly-report','design-review','project-brief','release-checklist','copy-review'].map((name,i)=>({
            name,displayName:name,folder:'/sample/'+name,enabled:true,issues:[],agents:[],
            service:i<4?name.toLowerCase():undefined,servers:i<4?[{label:name,id:'service:'+name,transport:'http',enabled:true}]:[],
            skills:i<4?[]:[{name,id:'personal:'+name,description:name}]
          }));
        });
        await click(dialog,'Plugins');
        await dialog.locator('.installed-list').first().waitFor();
        await snap('settings-plugins');
        await click(dialog,'Skills');
        await snap('settings-skills');
        await click(dialog,'Find and add more plugins');
        await page.locator('.directory-grid').first().waitFor();
        await page.mouse.move(1,1);
        if (process.env.ANNACODE_PLUGIN_GALLERY) {
          await page.setViewportSize({width:1440,height:900});
          const capture = async scene => {
            await page.mouse.move(1,1);
            for (const scheme of ['anna','paper','slate']) for (const theme of ['light','dark']) {
              await page.evaluate(({scheme,theme})=>Object.assign(document.documentElement.dataset,{scheme,theme}),{scheme,theme});
              await snap(scheme+'-'+scene+'-'+theme+'-retina');
            }
          };
          const workspace=page.getByRole('main');
          await capture('plugins');
          await click(workspace,'Skills');
          await capture('skill');
          await page.evaluate(()=>{
            window.galleryPlugins.unshift({
              name:'OpenAI Docs',displayName:'OpenAI Docs',service:'openai-docs',folder:'/sample/openai-docs',
              enabled:true,issues:[],agents:[],skills:[],
              servers:[{label:'OpenAI Docs',id:'service:openai-docs',transport:'http',enabled:true,destination:'https://developers.openai.com'}],
              inspectedTools:[
                ['search_openai_docs','Search across platform.openai.com, developers.openai.com, and learn.chatgpt.com docs. Results include URLs.'],
                ['list_openai_docs','List or browse pages from the documentation sites. Use this to explore available topics.'],
                ['fetch_openai_doc','Fetch the markdown for a specific documentation page. Prefer search first.'],
                ['list_api_endpoints','List all OpenAI API endpoint URLs available in the OpenAPI spec.'],
                ['get_openapi_spec','Get the OpenAPI spec for a specific API endpoint URL. Optionally filter code samples by language.'],
              ].map(([name,description])=>({name,description,schemaBytes:612})),
            });
          });
          await click(workspace,'Plugin options');
          await page.getByRole('menuitem',{name:'Refresh plugins'}).click();
          await click(workspace,'Connectors');
          await workspace.locator('.plugin-summary').filter({hasText:'OpenAI Docs'}).click();
          await workspace.getByRole('switch',{name:'Allow tool search_openai_docs'}).waitFor();
          await capture('mcp');
          await page.evaluate(() => {
            window.sampleNotes = {
              'Sprint review.md': '# Sprint review\n\n## What shipped\n\n– Faster search across projects\n– Keyboard shortcuts for tabs\n– A smaller installer',
              'Field notes.md': '# Morning at the studio\n\nLight falls from the high windows across the workbench. By nine the room is full of voices.',
              'Interview guide.md': '# Talking with users\n\n1. How did you get started?\n2. What slowed you down?\n3. What did you try next?',
              'Release plan.md': '# Release plan\n\n## Monday\nReview the first build with the team.\n\n## Tuesday\nInvite the pilot group.',
              'Design principles.md': '# Design principles\n\n**Clarity**\nShow the next action.\n\n**Consistency**\nUse familiar controls.',
              'Research brief.md': '# Research brief\n\nHow do people return to work after an interruption? Compare six interviews with the activity logs.',
            };
            window.fixtureArtifacts = {files:Object.keys(window.sampleNotes).map(path => ({
              path,project:'/sample/studio',catalog:{origin:'project',base_project:'/sample/studio',modified_at:Date.now()}
            })),errors:[]};
          });
          await openLibrary(page,'Artifacts');
          await workspace.locator('.artifact-thumbnail-paper').first().waitFor();
          await workspace.getByRole('heading',{name:'Your library',exact:true}).waitFor();
          await capture('library');
          continue;
        }
        await snap('plugins');
        await click(page.getByRole('main'),'Add local plugin or skill');
        await snap('add');
        await page.getByRole('menuitem',{name:'Install from GitHub…'}).click();
        const gh=page.getByRole('dialog',{name:'Install from GitHub'});
        await gh.getByRole('textbox').fill('example/docs');
        await gh.getByRole('button',{name:'Find'}).click();
        await gh.getByText('skills/design/SKILL.md').click();
        await gh.getByRole('button',{name:'Install and enable'}).waitFor();
        await snap('github-review');
        await gh.getByRole('button',{name:'Cancel'}).click();
        await click(page.getByRole('main'),'Skills');
        await snap('skills');
        {
          const area = page.getByRole('main');
          await area.locator('.directory-entry').filter({hasText:'test-plan'}).click();
          assert.equal(await area.getByLabel('Name',{exact:true}).inputValue(),'test-plan');
          await snap('template');
          await click(area,'Back to plugins');
        }
        await click(page.getByRole('main'),'Show all');
        await page.getByText('copy-review',{exact:true}).waitFor();
        await page.evaluate(()=>{delete window.galleryPlugins;document.documentElement.dataset.theme='light'});
        await click(page.getByRole('main'),'Plugin options');
        await page.getByRole('menuitem',{name:'Refresh plugins'}).click();
        await click(nav,'Search');
        const search = page.getByRole('dialog',{name:'Search workspace'});
        await snap('search');
        await search.getByRole('combobox').press('ArrowRight');
        assert.equal(await search.getByRole('button',{name:'Artifacts'}).getAttribute('aria-pressed'),'true');
        await search.getByRole('combobox').press('Escape');
        await search.waitFor({state:'hidden'});
        await click(nav,'Search');
        await click(search,'Close dialog');
        await search.waitFor({state:'hidden'});
        await click(nav,'Explore');
        const main = page.getByRole('main');
        await click(main,'Connectors');
        await main.locator('.installed-list .plugin-summary').first().click();
        await page.evaluate(()=>{window.sampleTools=[
          {name:'lookup',description:'Search across `platform.openai.com`, `developers.openai.com`, and `learn.chatgpt.com` docs. Use **search** before fetching a document. Results include links to the matching documentation.'},
          {name:'list_pages',description:'List pages in the documentation.'},
          {name:'fetch_document',description:'Fetch a document by URL. Include its headings and links in the response.'},
          {name:'list_api_endpoints',description:'List the endpoints in the API specification.'},
          {name:'get_openapi_spec',description:'Read the specification for an endpoint. Optionally include code samples.'},
        ].map(tool=>({...tool,schemaBytes:312}))});
        await click(main,'Connect and inspect tools');
        await main.getByRole('switch',{name:'Allow tool lookup'}).waitFor();
        const tools=main.locator('.mcp-tools');
        const description=tools.locator('details').first();
        for (const width of [1280,800]) {
          await page.setViewportSize({width,height:900});
          await page.waitForTimeout(250);
          const positions=await tools.getByRole('switch').evaluateAll(nodes=>nodes.map(n=>n.getBoundingClientRect().right));
          assert.equal(positions.length,5);
          assert.equal(new Set(positions).size,1);
          assert(await tools.evaluate(el=>el.scrollWidth<=el.clientWidth));
          assert.equal(await description.locator('summary small').innerText(),'Search across platform.openai.com, developers.openai.com, and learn.chatgpt.com docs.');
          await snap('tools-'+width);
          await description.locator('summary').press('Enter');
          await description.getByText(/Use search before/).waitFor();
          assert(await tools.evaluate(el=>el.scrollWidth<=el.clientWidth));
          await description.locator('summary').press('Space');
          await description.getByText(/Use search before/).waitFor({state:'hidden'});
        }
        await page.setViewportSize({width:1280,height:900});
        await page.evaluate(()=>document.documentElement.dataset.theme='dark');
        await snap('tools-dark');
        await page.evaluate(()=>document.documentElement.dataset.theme='light');
        await snap('connectors');
        await click(main,'Back to plugins');
        await snap('available-services');
        await click(main,'Connect GitHub');
        const serviceDialog=page.getByRole('dialog');
        await serviceDialog.getByLabel('Personal access token').fill('demo');
        await snap('github-service');
        await click(serviceDialog,'Connect');
        await serviceDialog.getByText(/Check your token/).waitFor();
        await click(serviceDialog,'Cancel');
        await click(main,'Connect Linear');
        await click(serviceDialog,'Continue in browser');
        await serviceDialog.getByText(/Complete sign-in/).waitFor();
        await click(serviceDialog,'Cancel');
        await page.waitForFunction(()=>window.didCancel);
        await main.getByRole('searchbox').fill('deepwiki');
        await click(main,'Connect DeepWiki');
        await click(serviceDialog,'Connect');
        await main.locator('.mcp-server[open]').getByText('DeepWiki',{exact:true}).first().waitFor();
        await main.getByRole('switch',{name:'Allow tool read_wiki_structure'}).waitFor();
        await click(main,'Disconnect…');
        await serviceDialog.getByText(/Remove DeepWiki and its local settings/).waitFor();
        assert.doesNotMatch(await serviceDialog.innerText(),/Keychain|account settings/);
        await click(serviceDialog,'Disconnect');
        await main.getByRole('button',{name:'Connect DeepWiki'}).waitFor();
        await page.evaluate(()=>document.documentElement.dataset.theme='dark');
        await snap('available-services-dark');
        await page.evaluate(()=>document.documentElement.dataset.theme='light');
        for (const item of ['Install plugin or skill…','Import MCP configuration…']) {
          await click(main,'Add local plugin or skill');
          await page.getByRole('menuitem',{name:item}).click();
          await main.locator('.package-review').getByText(/Installed · Disabled/).waitFor();
          await main.locator('.plugin-components').getByText(/https:\/\/example.test/).first().waitFor();
          assert.ok(await main.locator('[data-brand=github]').count()>0);
          await snap('package-review');
          await page.evaluate(()=>document.documentElement.dataset.theme='dark');
          await snap('package-review-dark');
          await page.evaluate(()=>document.documentElement.dataset.theme='light');
          await click(main,'Enable package');
          await main.locator('.package-review').getByText(/Installed · Enabled/).waitFor();
          await click(main,'Actions for plugin sample');
          await page.getByRole('menuitem',{name:'Uninstall…'}).click();
          await page.getByRole('dialog').getByRole('button',{name:'Uninstall',exact:true}).click();
          await main.locator('.package-review').waitFor({state:'hidden'});
        }
        await click(main,'Add local plugin or skill');
        await page.getByRole('menuitem',{name:'Create skill'}).click();
        const skills = main.locator('.skill-library');
        await skills.getByLabel('Name',{exact:true}).fill('notes-test');
        assert.equal(await skills.locator('article').count(),0);
        await snap('new-skill');
        await skills.getByLabel('Description').fill('Summarize meeting notes');
        await skills.getByLabel('Instructions').fill('# Notes\n\nSummarize the meeting and give each action an owner.');
        await click(skills,'Save skill');
        await click(skills,'Code');
        await skills.locator('li').filter({hasText:'name: notes-test'}).waitFor();
        await snap('skill');
        const menu = main.getByRole('group',{name:'Plugin type'});
        const skillsTab = await menu.getByRole('button',{name:'Skills'}).boundingBox();
        const connectorTab = await menu.getByRole('button',{name:'Connectors'}).boundingBox();
        assert.equal(skillsTab.y, connectorTab.y);
        await click(main,'Plugin options');
        await page.getByRole('menuitem',{name:'Refresh plugins'}).press('Escape');
        await page.setViewportSize({width:980,height:700});
        assert(await main.evaluate(el => el.scrollWidth <= el.clientWidth));
        await page.setViewportSize({width:1400,height:840});
        await page.evaluate(() => {
          const key = 'agent-harness/workbench/v1';
          const state = JSON.parse(localStorage.getItem(key));
          const source = state.chats.find(c=>c.mode==='chat');
          const chart = {id:'flow',kind:'chat-card',card:{kind:'diagram',title:'Flow',direction:'right',
            nodes:[{id:'one',label:'Request'},{id:'two',label:'Response'}],edges:[{from:'one',to:'two'}]}};
          const designs = ['Field Notes','Request flow','A visual diary'].map((title,i) => ({
            ...source,mode:'chat',design:true,title,id:'bcd'[i].repeat(32),
            entries:i===0 ? [{id:'file',kind:'artifact',file:{project:'/tmp',path:'poster-1.html'}}] : i===1 ? [chart] : [],
          }));
          source.entries.push({id:'suggest',kind:'connector-suggestion',suggestion:{id:'fixture:docs',label:'Docs',operation:'read',purpose:'Read the project notes.'}});
          sessionStorage.setItem('fixture/workbench-restore',JSON.stringify({...state,active:source.id,chats:[...state.chats,...designs]}));
        });
        await page.reload();
        const suggestion = page.getByRole('article',{name:'Connector suggestion for Docs'});
        await suggestion.waitFor();
        await snap('suggestion');
        await click(suggestion,'Review connector');
        await main.locator('.mcp-server[open]').waitFor();
        await openLibrary(page,'Design');
        await page.locator('.ds-cover iframe').contentFrame().getByText('Field Notes').waitFor();
        assert.equal(await page.locator('.ds-cover iframe').getAttribute('sandbox'),'');
        await page.locator('.ds-cover img').waitFor();
        await snap('gallery');
        await click(page,'Set up design system');
        const system = page.locator('.ds-system');
        await system.getByPlaceholder('Untitled design system').fill('Studio');
        await snap('system');
        const name = system.getByPlaceholder('Untitled design system');
        assert(await name.evaluate(el=>el.offsetTop > el.parentElement.offsetTop));
        await page.setViewportSize({width:980,height:700});
        assert(await system.evaluate(el => el.scrollWidth <= el.clientWidth));
        await system.getByLabel('Import design tokens').setInputFiles({name:'tokens.css',mimeType:'text/css',buffer:Buffer.from(':root { --color-primary: #124578; }')});
        await system.getByText('tokens.css',{exact:true}).waitFor();
        console.log(engine+' workspace surfaces passed');
        continue;
      }
      if(process.env.ANNACODE_REPLY_QA){
        await page.evaluate(()=>{
          const state=JSON.parse(localStorage.getItem('agent-harness/workbench/v1'));
          const chat=state.chats.find(c=>c.id===state.active);
          chat.title='Search results';
          chat.entries=[
            {id:'start',kind:'user',text:'How does the search page load results?'},
            {id:'summary',kind:'agent',text:'Each change to the query starts a request. The page caches matching results and updates the list when a response arrives.',complete:true},
          ];
          sessionStorage.setItem('fixture/workbench-restore',JSON.stringify(state));
        });
        await page.reload();
        await page.getByText('How does the search page load results?',{exact:true}).waitFor();
        const shot=async label=>{
          if(process.env.ANNACODE_QA_SCREENSHOTS)
            await page.screenshot({path:process.env.ANNACODE_QA_SCREENSHOTS+'/'+engine+'-'+label+'.png'});
        };
        await page.evaluate(()=>document.documentElement.dataset.theme='dark');
        const form=page.getByRole('form',{name:'Send a task'});
        const input=form.getByRole('textbox',{name:'Task'});
        const submit=async prompt=>{
          await page.evaluate(()=>delete window.traceEvent);
          if(prompt) await input.fill(prompt);
          await input.press('Enter');
          await page.waitForFunction(()=>!!window.traceEvent);
        };
        const event=event=>page.evaluate(value=>window.traceEvent(value),event);
        const first='I found the cause in the search cache. Older results can replace a newer response.';
        const second='The change keeps the most recent request and ignores late responses.';
        const add=page.getByRole('dialog',{name:'Reply to AnnaCode'});
        async function select(text){
          const line=page.locator('.message.agent .assistant-markdown p').getByText(text,{exact:true}).last();
          await line.scrollIntoViewIfNeeded();
          await line.evaluate(el=>{
            const range=document.createRange(); range.selectNodeContents(el);
            const selection=getSelection();selection.removeAllRanges();selection.addRange(range);
            el.dispatchEvent(new MouseEvent('mouseup',{bubbles:true}));
          });
          await add.waitFor();
          assert.equal(await add.locator('blockquote').textContent(),text);
        }
        await submit('Fix stale results on the search page and run the relevant checks.');
        await event({type:'user_message',text:first});
        const tool=async (id,name,args)=>event({type:'tool_started',id,name,input:JSON.stringify(args)});
        const done=(id,name,result='ok')=>event({type:'tool_finished',id,name,result,status:'succeeded'});
        await tool('a','read_file',{path:'src/search.ts'});
        await done('a','read_file');
        await event({type:'user_message',text:second});
        await tool('b','run_check',{executable:'npm',args:['test']});
        const row=page.locator('[data-code-stage]').last();
        await row.waitFor();
        assert.equal(await row.locator('.code-live-link').count(),0);
        await page.setViewportSize({width:1150,height:490});
        await event({type:'tool_output',id:'b',stream:'stdout',text:'Checking search cache…'});
        await row.locator('.stage-clock').waitFor({state:'visible', timeout:5000});
        await row.getByText('View live output').click();
        await row.locator('.stage-clock').waitFor({state:'visible'});
        await event({type:'tool_output',id:'b',stream:'stdout',text:'\n12 checks passed'});
        await page.locator('.code-inline-output').filter({hasText:'12 checks passed'}).waitFor();
        await page.waitForTimeout(230);
        await page.waitForFunction(()=>{
          const output=document.querySelector('.code-inline-output');
          return output && output.getBoundingClientRect().bottom <= output.closest('.transcript').getBoundingClientRect().bottom+1;
        },null,{timeout:3500});
        await page.setViewportSize({width:1150,height:770});
        await page.mouse.move(20,40);
        await shot('output');
        await row.click();
        await input.fill('Keep the public API.');
        const message=page.locator('.message.agent .assistant-markdown p').getByText(first,{exact:true});
        await message.dblclick({position:{x:24,y:9}});
        await add.waitFor({timeout:3000});
        await add.locator('textarea').press('Escape');
        await page.mouse.move(20,40);
        await select(first);
        await add.locator('textarea').fill('Can this happen on mobile too?');
        await shot('selection');
        await add.locator('textarea').press('Enter');
        assert.equal(await input.inputValue(),'Keep the public API.');
        await select(second);
        await add.locator('textarea').fill('Add a regression test.');
        await add.getByRole('button',{name:'Add to message'}).click();
        const chips=form.locator('.message-replies > div');
        assert.equal(await chips.count(),2);
        await chips.first().getByRole('button',{name:'Edit reply'}).click();
        assert.match(await add.locator('textarea').inputValue(),/mobile/);
        await add.locator('textarea').fill('Test mobile too.');
        await add.locator('textarea').press('Enter');
        await shot('multiple');
        await input.press('Enter');
        await form.getByRole('button',{name:'Edit queued message'}).click();
        assert.equal(await chips.count(),2);
        await chips.last().getByRole('button',{name:'Remove quote'}).click();
        await done('b','run_check','exit status: 0\n12 checks passed');
        await page.evaluate(()=>window.finishReview());
        await page.getByText('Review received.',{exact:true}).last().waitFor();
        await select(second);
        await add.locator('textarea').press('Escape');
        assert.equal(await chips.count(),1);
        await submit();
        const wire=await page.evaluate(()=>window.sentReview.prompt);
        assert.ok(wire.includes(first) && wire.includes('Test mobile too.') && wire.includes('Keep the public API.'));
        assert.ok(!wire.includes(second));
        assert.equal(await chips.count(),0);
        await page.locator('.sent-reply').filter({hasText:'Test mobile too.'}).waitFor();
        await select(second);
        await add.locator('textarea').fill('Keep the change.');
        await add.locator('textarea').press('Enter');
        assert.equal(await input.inputValue(),'');
        await input.press('Meta+Enter');
        await page.waitForFunction(()=>window.steeredPrompt?.includes('Keep the change.'), null, {timeout:4000});
        assert.ok((await page.evaluate(()=>window.steeredPrompt)).includes(second));
        assert.equal(await chips.count(),0);
        await page.evaluate(()=>window.finishReview());
        await page.getByRole('button',{name:'Chat mode',exact:true}).click();
        await page.getByRole('navigation',{name:'Chat navigation'}).getByRole('button',{name:'New chat'}).click();
        await submit('Проверь текст презентации');
        await page.evaluate(()=>window.finishReview());
        await page.getByText('Review received.',{exact:true}).last().waitFor();
        await page.locator('.message.user .user-markdown p').last().dblclick({position:{x:12,y:9}});
        const note=page.getByRole('dialog',{name:'Ответить AnnaCode'}).locator('textarea');
        await note.fill('Проверь ещё и цифры');
        await note.press('Enter');
        await submit();
        const reply=await page.evaluate(()=>window.sentReview.prompt);
        assert.ok(reply.includes('> Проверь') && reply.includes('Мой ответ — Проверь ещё и цифры'));
        await page.evaluate(()=>window.finishReview());
        console.log(engine+' selection, queue, reply, steering, output and Chat passed');
        continue;
      }
      if(process.env.ANNACODE_CODE_TITLE_QA){
        await page.emulateMedia({reducedMotion:'no-preference'});
        for (const manual of [false,true]) {
          await page.getByRole('button',{name:'New session in example'}).click();
          await page.evaluate(()=>{window.delayTitle=true;delete window.resolveTitle;delete window.traceEvent;});
          const prompt=manual?'Check local changes':'Review project files';
          const form=page.getByRole('form',{name:'Send a task'});
          await form.getByRole('textbox',{name:'Task'}).fill(prompt);
          await form.getByRole('button',{name:'Send',exact:true}).click();
          await page.waitForFunction(()=>window.resolveTitle && !!window.traceEvent);
          const title=page.locator('.toolbar-title-menu');
          await title.getByText(prompt,{exact:true}).waitFor();
          if (manual) {
            await title.click();
            await page.getByRole('menuitem',{name:'Rename',exact:true}).click();
            const field=page.getByRole('textbox',{name:'Rename conversation'});
            await field.fill('My own title');
            await field.press('Enter');
          }
          await page.evaluate(()=>window.resolveTitle('Project review'));
          const name=manual?'My own title':'Project review';
          await title.getByText(name,{exact:true}).waitFor();
          const row=page.locator('.chat-row[data-current] strong').first();
          if (!manual) await page.waitForFunction(()=>document.querySelector('.chat-row[data-current] strong.code-title-reveal'));
          const send=e=>page.evaluate(event=>window.traceEvent(event),e);
          await send({type:'tool_started',id:'read',name:'read_file',input:'{"path":"README.md"}'});
          await send({type:'tool_finished',id:'read',name:'read_file',status:'succeeded',result:'OK'});
          await send({type:'response_started'});
          await send({type:'turn_estimate',output_tokens:135});
          await send({type:'text',text:'I checked the project documentation.'});
          await page.locator('.code-stream-footer').getByText(/≈135 tokens/).waitFor();
          assert.equal(await page.locator('[data-live-turn-phase]').count(),1);
          await send({type:'turn_usage',output_tokens:171});
          await page.locator('.code-stream-footer').getByText(/171 tokens/).waitFor();
          if(process.env.ANNACODE_QA_SCREENSHOTS && !manual) {
            await page.waitForTimeout(900);
            await page.screenshot({path:process.env.ANNACODE_QA_SCREENSHOTS+'/'+engine+'-stream.png'});
          }
          if (manual) {
            await send({type:'independent_review_started',id:'review',task:'Review the result',candidate:'Done',evidence:[],history_messages:2});
            await send({type:'independent_review_finished',id:'review',verdict:'passed',summary:'Verified'});
          }
          await page.evaluate(()=>window.finishReview());
          await page.locator('.code-stream-footer').waitFor({state:'detached'});
          await page.locator('.agent-stages [data-code-stage]').last().click();
          await page.locator('.code-stage-details [title="171 output tokens"]').waitFor();
          assert.equal(await row.textContent(),name);
        }
        console.log(engine+' Code title, rename, streaming and exact usage passed');
        continue;
      }
      if(process.env.ANNACODE_DOCS_QA){
        const form=page.getByRole('form',{name:'Send a task'});
        await form.locator('button[aria-label="Output format: Auto"]').click();
        await page.getByRole('menuitemradio',{name:/Editable document/}).click();
        await form.getByRole('textbox',{name:'Task'}).fill('Поищи мне информаци о том какой была погода в 1945 в Москве 15 августа');
        await form.getByRole('button',{name:'Send',exact:true}).click();
        const choice=form.getByRole('group',{name:'Docs',exact:true});
        await choice.waitFor({timeout:4000});
        assert.equal(await page.evaluate(()=>window.sentReview),undefined);
        const docs=process.env.ANNACODE_DOCS_QA==='docs';
        await choice.getByRole('button').nth(docs?1:0).click();
        await page.waitForFunction(()=>!!window.sentReview);
        assert.equal(await page.evaluate(()=>window.sentReview.output),docs?'docs':'chat');
        console.log(engine+' confirmed '+(docs?'Docs':'chat'));
        continue;
      }
      if(process.env.ANNACODE_STATUS_QA){
        // Exercise the same live indicator before any tools in Code and in a new Chat.
        for (const mode of ['code','chat']) {
          if (mode === 'chat') {
            await page.getByRole('button',{name:'Chat mode',exact:true}).click();
            await page.getByRole('navigation',{name:'Chat navigation'}).getByRole('button',{name:'New chat'}).click();
          }
          await page.evaluate(()=>{delete window.traceEvent;document.documentElement.dataset.theme='dark'});
          const form=page.getByRole('form',{name:'Send a task'});
          await form.getByRole('textbox',{name:'Task'}).fill(mode==='chat' ? 'Помоги составить план презентации' : 'Review the project structure');
          await form.getByRole('button',{name:'Send',exact:true}).click();
          await page.waitForFunction(()=>!!window.traceEvent);
          const live=page.locator('.stage-wait [data-live-turn-phase]');
          await page.evaluate(()=>window.traceEvent({type:'design_activity',kind:'section',label:'Colors',refining:false}));
          await live.getByText(mode==='chat'?'Думаю…':'Thinking…',{exact:true}).waitFor();
          assert.equal(await page.locator('.ds-roll').count(),0);
          await live.locator('.anna-thinking').waitFor();
          const line = form.locator('.composer-line');
          const add = await form.getByRole('button',{name:'Composer actions'}).boundingBox();
          const input = await line.getByRole('textbox',{name:'Task'}).boundingBox();
          const stop = await line.getByRole('button',{name:'Stop',exact:true}).boundingBox();
          assert(mode === 'code' ? add.y >= input.y + input.height : add.x + add.width <= input.x);
          assert(input.x + input.width <= stop.x + 1);
          assert(Math.abs(input.y + input.height / 2 - stop.y - stop.height / 2) <= 1);
          await live.locator('.stage-clock').waitFor();
          await page.evaluate(()=>window.traceEvent({type:'turn_estimate',output_tokens:135}));
          if (mode === 'code') {
            await live.getByText(/≈135 tokens/).waitFor();
            await page.evaluate(()=>window.traceEvent({type:'turn_estimate',output_tokens:1123}));
            await live.getByText(/≈1[.,]1K/i).waitFor();
          } else assert.doesNotMatch(await live.innerText(), /135/);
          assert.equal(await live.locator('.stage-clock').getAttribute('aria-hidden'),'true');
          if (mode === 'code') await page.emulateMedia({reducedMotion:'no-preference'});
          const notice = page.locator('.export-notice');
          const startExport = async () => {
            if (mode === 'code') {
              await page.locator('.workspace-toolbar').getByRole('button',{name:'Workspace panels'}).click();
              await page.getByRole('menuitem',{name:'Export conversation'}).click();
            } else {
              await page.getByRole('button',{name:'Export conversation'}).click();
            }
            await page.waitForFunction(()=>!!window.finishExport);
            assert.equal(await notice.count(),0);
          };
          const finishExport = result => page.evaluate(result=>window.finishExport(result),result);
          await startExport();
          assert.ok((await page.evaluate(()=>window.exportedMarkdown)).includes(mode==='chat'?'Помоги составить':'Review the project'));
          await finishExport(false);
          await page.waitForFunction(()=>!document.querySelector('[aria-label="Export conversation"]:disabled'));
          assert.equal(await notice.count(),0);
          await startExport();
          await finishExport('failure');
          await notice.getByRole('alert').getByText('Fixture save failed').waitFor();
          await notice.getByRole('button').click();
          await startExport();
          await finishExport(true);
          await notice.getByRole('status').filter({hasText:mode==='chat'?'Чат сохранён в Markdown':'Conversation saved as Markdown'}).waitFor();
          assert.equal(await live.isVisible(),true);
          await page.waitForFunction(()=>{
            const notice=document.querySelector('.export-notice');
            return notice && getComputedStyle(notice).opacity==='1';
          });
          assert.ok(await notice.evaluate(el=>{
            const box=el.getBoundingClientRect(), parent=el.parentElement.getBoundingClientRect();
            return box.width>100 && box.height>20 && box.left>=parent.left && box.right<=parent.right && box.top>=parent.top;
          }));
          if(process.env.ANNACODE_QA_SCREENSHOTS)
            await page.screenshot({scale:'css',path:process.env.ANNACODE_QA_SCREENSHOTS+'/'+engine+'-export-'+mode+'.png'});
          if (mode === 'chat') await notice.getByRole('button',{name:'Закрыть'}).click();
          else await page.mouse.move(1,1);
          await notice.waitFor({state:'detached'});
          await page.emulateMedia({reducedMotion:'reduce'});
          await live.scrollIntoViewIfNeeded();
          if(process.env.ANNACODE_QA_SCREENSHOTS)
            await page.screenshot({path:process.env.ANNACODE_QA_SCREENSHOTS+'/'+engine+'-'+mode+'.png'});
          await live.click();
          await page.locator('.stage-wait [data-phase=reasoning]').waitFor();
          await live.click();
          await page.evaluate(()=>window.finishReview());
          await live.waitFor({state:'hidden'});
          await page.locator('.agent-stage > button').last().waitFor();
        }
        await page.getByRole('button',{name:'Code mode',exact:true}).click();
        const click=name=>page.getByRole('button',{name,exact:true}).click();
        await click('Chat mode');
        await openLibrary(page,'Design');
        await page.setViewportSize({width:1420,height:940});
        await page.getByPlaceholder('Project name').fill('Ledgerline');
        await click('Create');
        const input = page.getByRole('textbox',{name:'Task',exact:true});
        await input.fill('Keep everything else the same. Make the primary color one shade lighter. Only change the heading font to something more geometric. Leave the body font and everything else as is.');
        await click('Send');
        await page.waitForFunction(()=>!!window.traceEvent);
        const emit=event=>page.evaluate(value=>window.traceEvent(value),event);
        const tool=(id,name,params)=>emit({type:'tool_started',id,name,input:JSON.stringify(params)});
        const done=(id,name)=>emit({type:'tool_finished',id,name,status:'succeeded',result:'{}'});
        const lane=page.locator('.ds-work .activity-lane');
        const bar=lane.locator('.agent-stage > button');
        const live=lane.locator('.stage-live');
        const shot=async label=>{
          assert(await lane.evaluate(node=>node.scrollWidth<=node.clientWidth+1));
          if(process.env.ANNACODE_QA_SCREENSHOTS)
            await lane.screenshot({path:process.env.ANNACODE_QA_SCREENSHOTS+'/'+engine+'-'+label+'.png'});
        };
        await page.evaluate(()=>document.documentElement.dataset.theme='dark');
        await live.waitFor();
        assert.equal(await bar.count(),0);
        const logo = live.locator('.anna-thinking');
        const animation = () => logo.evaluate(node=>getComputedStyle(node,'::before').animationName);
        assert.equal(await animation(),'none');
        assert.match(await logo.evaluate(node=>getComputedStyle(node,'::before').backgroundImage),/anna-thinking/);
        await page.emulateMedia({reducedMotion:'no-preference'});
        await page.evaluate(()=>document.documentElement.dataset.motion='full');
        assert.equal(await animation(),'anna-thinking-cycle');
        const pose = await logo.evaluate(node=>getComputedStyle(node,'::before').transform);
        await page.waitForFunction(initial=>getComputedStyle(document.querySelector('.stage-live .anna-thinking'),'::before').transform !== initial,pose);
        await shot('waiting');
        const activity = (kind,label)=>emit({type:'design_activity',kind,label,refining:false});
        await activity('section','Colors');
        await bar.filter({hasText:'Building layout'}).waitFor();
        await live.getByText('Composing section “Colors”').waitFor();
        await bar.evaluate(async node=>{await Promise.all(node.getAnimations().map(anim=>anim.finished));});
        assert.equal(await page.locator('.ds-work .stage-live').count(),1,'the visible design phase must not be repeated above the composer');
        await shot('creating');
        const brand = await logo.elementHandle();
        await activity('button','Save invoice');
        await live.getByText('Styling button “Save invoice”').waitFor();
        assert(await brand.evaluate(node=>node.isConnected));
        await page.emulateMedia({reducedMotion:'reduce'});
        await activity('navigation','');
        assert.equal(await live.locator('.ds-roll > span:last-child').evaluate(node=>getComputedStyle(node).animationName),'none');
        await shot('navigation');
        const edit=async i=>tool(String(i),'replace_text',{path:'Ledgerline Design System.dc.html',before:'Header',after:'Title'});
        for(let i=1;i<=3;i++){await edit(i);await done(String(i),'replace_text');}
        await emit({type:'user_message',text:'Now the geometric heading font (Jost).'});
        for(let i=4;i<=6;i++){await edit(i);await done(String(i),'replace_text');}
        await edit(7);
        await bar.filter({hasText:'Polishing layout ×4'}).waitFor();
        assert.match(await lane.innerText(),/Polishing layout ×3[\s\S]*Now the geometric[\s\S]*Polishing layout ×4/);
        assert.match(await live.innerText(),/Polishing Ledgerline Design System/);
        await shot('refining');
        if(process.env.ANNACODE_QA_SCREENSHOTS)
          await page.locator('.ds-work > aside').screenshot({path:process.env.ANNACODE_QA_SCREENSHOTS+'/'+engine+'-panel.png'});
        await bar.first().focus();
        await page.keyboard.press('Enter');
        await lane.locator('.activity-timeline').waitFor();
        assert.equal(await bar.last().getAttribute('aria-expanded'),'false');
        await bar.first().click();
        await bar.first().blur();
        await done('7','replace_text');
        await emit({type:'model_progress',text:'Added “Notes for the client” field'});
        await live.getByText('Added “Notes for the client” field').waitFor();
        await shot('progress');
        await emit({type:'artifact_checked',path:'studio.html',method:'read_back',status:'passed',error:null});
        await bar.filter({hasText:'Final touches'}).waitFor();
        await tool('8','inspect_preview',{});
        await live.getByText('Reviewing the layout…').waitFor();
        await page.evaluate(()=>document.documentElement.dataset.theme='light');
        await shot('checking');
        await done('8','inspect_preview');
        await emit({type:'reasoning',text:'Preparing summary'});
        assert.doesNotMatch(await live.innerText(),/Notes for the client/);
        await emit({type:'chat_artifact_available',path:'studio.html'});
        await page.evaluate(()=>window.finishReview());
        await live.waitFor({state:'hidden'});
        await lane.getByText('Review received.').waitFor();
        await lane.getByText('Check contrast').waitFor();
        const mini=page.locator('.ds-render-mini iframe');
        await mini.waitFor();
        assert.equal(await mini.getAttribute('sandbox'),'');
        assert.match(await mini.getAttribute('srcdoc'), /Studio fixture/);
        await page.waitForFunction(()=>{
          const suggestion=document.querySelector('.design-next > button:last-child');
          return suggestion && suggestion.getBoundingClientRect().bottom <= suggestion.closest('.transcript').getBoundingClientRect().bottom + 1;
        },undefined,{timeout:1600});
        if(process.env.ANNACODE_QA_SCREENSHOTS)
          await page.locator('.ds-work > aside').screenshot({path:process.env.ANNACODE_QA_SCREENSHOTS+'/'+engine+'-review.png'});
        await mini.waitFor({state:'hidden'});
        await shot('complete');
        await lane.getByText('Adapt the layout for…').click();
        await page.getByRole('menuitem',{name:'Tablet'}).click();
        await page.waitForFunction(()=>document.querySelector('.design-next')===null);
        assert.match(await input.inputValue(),/tablet/);
        console.log(engine+' agent stages passed');
        continue;
      }
      if(process.env.ANNACODE_DESIGN_QA){
        page.setDefaultTimeout(5000);
        await page.setViewportSize({width:1400,height:840});
        const click=name=>page.getByRole('button',{name,exact:true}).click();
        await click('Chat mode');
        await openLibrary(page,'Design');
        await page.getByPlaceholder('Project name').fill('Test studio');
        const snap=async label=>{if(process.env.ANNACODE_QA_SCREENSHOTS)await page.screenshot({path:process.env.ANNACODE_QA_SCREENSHOTS+'/'+engine+label+'.png'})};
        const resizing = async (label, reset) => {
          const handle = page.getByRole('separator', {name:label});
          const pane = page.locator('.ds > aside');
          const start = await pane.boundingBox();
          const grip = await handle.boundingBox();
          const x = grip.x + grip.width / 2, y = grip.y + grip.height / 2;
          assert(Math.abs(start.x + start.width - x) < 1, 'divider follows design pane');
          await page.mouse.move(x, y);
          await page.mouse.down();
          await page.mouse.move(x + 75, y, {steps:5});
          assert(Math.abs((await pane.boundingBox()).width - start.width - 75) < 1);
          await page.mouse.move(x + 40, y, {steps:3});
          await page.mouse.up();
          await handle.press('ArrowLeft');
          const resized = (await pane.boundingBox()).width;
          assert(Math.abs(resized - start.width - 24) < 1);
          if (reset) {
            await handle.dblclick();
            assert(Math.abs((await pane.boundingBox()).width - start.width) < 1);
          }
          return resized;
        };
        for (const theme of ['light','dark']) {
          await page.evaluate(t=>document.documentElement.dataset.theme=t,theme);
          await page.setViewportSize({width:760,height:750});
          assert.ok(await page.locator('.ds-home form').evaluate(el=>el.scrollWidth <= el.clientWidth+1));
          assert.ok(await page.getByRole('button',{name:'Create',exact:true}).isEnabled());
        }
        await page.setViewportSize({width:1400,height:840});
        await resizing('Design dashboard width', true);
        await page.getByPlaceholder('Project name').focus();
        await snap('home');
        await click('Design project');
        await page.getByRole('menuitemradio',{name:'Local design'}).waitFor();
        await page.keyboard.press('Escape');
        assert.equal(await page.locator('.ds-home select').count(),0);
        await click('Create');
        assert.equal(await page.locator('.ds-work select,.ds-source-panel').count(),0);
        assert.equal(await page.getByText(/Use GitHub|Build from connectors|Add Figma link|^Paste$/).count(),0);
        await page.getByPlaceholder('Describe what you want to create…',{exact:true}).waitFor();
        const chatWidth = await resizing('Design chat width', false);
        const checkDesignRows = async () => {
          const bottoms = await page.locator('.ds-work').evaluate(el =>
            ['aside > header', 'section > header:first-child', 'aside > nav', 'section > header:nth-child(2)']
              .map(selector => el.querySelector(':scope > ' + selector).getBoundingClientRect().bottom));
          assert.equal(bottoms[0], bottoms[1], 'title and tab row end on one baseline');
          assert.equal(bottoms[2], bottoms[3], 'chat and project rules meet');
        };
        await checkDesignRows();
        const divider = page.getByRole('separator',{name:'Design chat width'});
        await divider.press('Home');
        await checkDesignRows();
        assert.equal((await page.locator('.ds-work > aside').boundingBox()).width,300);
        assert(await page.locator('.ds-work .composer-actions').evaluate(el=>el.scrollWidth<=el.clientWidth));
        await divider.press('End');
        await checkDesignRows();
        assert((await page.locator('.ds-work > section').boundingBox()).width>=400);
        await page.setViewportSize({width:1060,height:740});
        await checkDesignRows();
        assert((await page.locator('.ds-work > section').boundingBox()).width>=400);
        await page.setViewportSize({width:1400,height:840});
        await divider.dblclick();
        await resizing('Design chat width', false);
        await page.getByRole('textbox',{name:'Task',exact:true}).focus();
        await snap('start');
        await page.evaluate(()=>window.studioUpload=true);
        await page.getByRole('button',{name:/Upload brand files/}).click();
        await page.getByText('brand.css',{exact:true}).first().waitFor();
        await click('Start with a sketch');
        const rect=await page.getByLabel('Sketch canvas').boundingBox();
        const stroke = async (x,y,x2,y2) => {
          await page.mouse.move(rect.x+x,rect.y+y);
          await page.mouse.down();
          await page.mouse.move(rect.x+x2,rect.y+y2,{steps:5});
          await page.mouse.up();
        };
        await stroke(170,170,215,170);
        await click('Undo');
        assert.equal(await page.locator('.ds-sketch polyline').count(),0);
        await click('Redo');
        await page.locator('.ds-sketch polyline').first().waitFor({state:'attached'});
        await click('Box');
        await stroke(145,145,555,585);
        await stroke(170,202,323,314);
        await stroke(350,272,415,297);
        for (const x of [170,295,420]) await stroke(x,370,x+110,490);
        await click('Pen');
        await stroke(145,345,555,345);
        await stroke(350,220,524,220);
        await stroke(350,240,488,240);
        await stroke(170,520,490,520);
        await stroke(170,540,435,540);
        await click('Arrow');
        await stroke(566,245,611,225);
        await stroke(566,405,611,385);
        await click('Text');
        const labelInput = page.locator('.ds-sketch input');
        await labelInput.fill('Hero');
        await page.getByLabel('Sketch canvas').click({position:{x:622,y:230}});
        await labelInput.fill('Pricing');
        await page.getByLabel('Sketch canvas').click({position:{x:622,y:390}});
        await click('Pen');
        assert.equal(await page.locator('.ds-sketch text').count(),2);
        await snap('sketch');
        await click('Save sketch');
        await checkDesignRows();
        const studioTabs = page.locator('.ds-work > aside > nav');
        await studioTabs.getByText('Comments',{exact:true}).click();
        await page.getByPlaceholder('Feedback for the next turn').fill('Keep the pricing section below the hero');
        await click('Add comment');
        await studioTabs.getByText('Chat',{exact:true}).click();
        await page.getByRole('textbox',{name:'Task',exact:true}).fill('Design test brief');
        await click('Send');
        await page.frameLocator('iframe[title="Design canvas"]').getByText('Studio fixture').waitFor();
        assert.match(await page.evaluate(()=>window.studioRequest.prompt),/Pen/);
        assert.match(await page.evaluate(()=>window.studioRequest.prompt),/Keep the pricing section below the hero/);
        assert.deepEqual(await page.evaluate(()=>window.studioRequest.attachment_ids),['studio-brand']);
        assert.equal(await page.getByRole('button',{name:'Edit',exact:true}).getAttribute('aria-pressed'),'true');
        await page.locator('.ds-hit').click({position:{x:50,y:38}});
        await page.waitForFunction(()=>document.querySelector('.ds-frame iframe')?.contentDocument?.querySelector('#ds-selection')?.textContent.includes('nth-child'));
        await page.getByLabel('font-size',{exact:true}).fill('42px');
        await page.waitForTimeout(300);
        await snap('edit');
        assert.equal(await page.frameLocator('iframe[title="Design canvas"]').locator('h1').evaluate(el=>getComputedStyle(el).fontSize),'42px');
        await page.getByLabel('Element text').fill('Edited & <strong>');
        await page.frameLocator('iframe[title="Design canvas"]').getByText('Edited & <strong>').waitFor();
        await click('Undo edit');
        await page.frameLocator('iframe[title="Design canvas"]').getByText('Studio fixture').waitFor();
        await click('Redo edit');
        const canvas = page.frameLocator('iframe[title="Design canvas"]');
        const last = canvas.getByText('End of long page',{exact:true});
        await last.evaluate(el=>el.scrollIntoView({block:'end'}));
        assert(await last.evaluate(el=>el.ownerDocument.defaultView.scrollY > 10000));
        const endRect = await last.boundingBox();
        await page.mouse.click(endRect.x+10,endRect.y+endRect.height/2);
        assert.equal(await page.getByLabel('Element text').inputValue(),'End of long page');
        await page.getByLabel('Element text').fill('Edited last section');
        await canvas.getByText('Edited last section').waitFor();
        await page.waitForFunction(()=>document.querySelector('.ds-frame iframe')?.contentWindow.scrollY > 10000);
        const heading = canvas.locator('h1');
        await heading.evaluate(el=>{
          const win=el.ownerDocument.defaultView;
          win.print=()=>{window.printedDesign=el.ownerDocument.documentElement.outerHTML};
        });
        await click('Export design');
        await page.getByRole('menuitem',{name:'Print / PDF'}).click();
        const printed=await heading.evaluate(()=>window.printedDesign);
        assert.match(printed,/Edited last section/);
        assert.match(printed,/Edited &amp; &lt;strong&gt;/);
        await page.emulateMedia({media:'print'});
        assert.equal(await canvas.getByText('Edited last section').evaluate(el=>getComputedStyle(el).outlineStyle),'none');
        await page.emulateMedia({media:'screen'});
        if (engine==='Chromium') {
          const preview=await context.newPage();
          await preview.setContent(printed);
          const pdf=await preview.pdf({format:'A4',printBackground:true});
          assert.ok((pdf.toString('latin1').match(/\/Type\s*\/Page\b/g)??[]).length>5,'long design spans multiple pages');
          if (process.env.ANNACODE_QA_SCREENSHOTS) await fs.writeFile(process.env.ANNACODE_QA_SCREENSHOTS+'/design-pages.pdf',pdf);
          await preview.close();
        }
        await click('Save copy');
        await page.getByRole('button',{name:'Page',exact:true}).getByText('revision.html').waitFor();
        assert.match(await page.evaluate(()=>window.designCopy),/42px/);
        assert.match(await page.evaluate(()=>window.designCopy),/Edited &amp; &lt;strong&gt;/);
        await click('Present');await click('Exit');
        await click('Canvas');
        await page.locator('.ds-artboard iframe').first().waitFor();
        const board=await page.getByLabel('Design board').boundingBox();
        const first=page.locator('.ds-artboard').first();
        const pos=await first.boundingBox();
        await page.mouse.move(pos.x+20,pos.y+30);await page.mouse.down();
        await page.mouse.move(pos.x+48,pos.y+52,{steps:5});await page.mouse.up();
        assert(Math.abs((await first.boundingBox()).x-pos.x-28)<2);
        await click('Undo layout');
        assert(Math.abs((await first.boundingBox()).x-pos.x)<2);
        await click('Redo layout');
        await click('Frame');
        await page.mouse.move(board.x+45,board.y+board.height-160);await page.mouse.down();
        await page.mouse.move(board.x+270,board.y+board.height-25,{steps:6});await page.mouse.up();
        await page.getByLabel('Frame name').fill('Checkout');
        await click('Fit canvas');
        await snap('canvas');
        await click('Design Files');await click('Canvas');
        await page.getByRole('button',{name:'Checkout'}).waitFor();
        await page.locator('.ds-artboard button').first().click();
        await page.locator('.ds-hit').waitFor();
        await click('Page');
        await page.getByRole('menuitemradio',{name:'revision.html'}).click();
        await page.frameLocator('iframe[title="Design canvas"]').getByText('Edited & <strong>').waitFor();

        await page.locator('.ds-result button').first().click();
        await page.locator('.ds-result').getByText('Hide').click();
        assert.equal(await page.locator('.ds-work>section').isVisible(),false);
        await page.locator('.ds-result').getByText('Open').click();
        await click('Back to designs');
        await page.locator('.ds-cards button').filter({hasText:'Test studio'}).click();
        assert.equal((await page.locator('.ds-work > aside').boundingBox()).width, chatWidth);
        await page.locator('.ds-work > section > header').getByRole('button',{name:'Sketch',exact:true}).click();
        await page.locator('.ds-sketch polyline').first().waitFor({state:'attached'});
        await page.waitForTimeout(500);
        await page.reload();
        await page.locator('.ds-work').waitFor();
        await studioTabs.getByText('Comments (1)',{exact:true}).click();
        await page.locator('.ds-work > aside p').filter({hasText:'Keep the pricing section below the hero'}).waitFor();
        await studioTabs.getByText('Chat',{exact:true}).click();
        await page.setViewportSize({width:740,height:790});
        await page.evaluate(()=>document.documentElement.dataset.theme='dark');
        await page.locator('.ds-work > section > header').getByRole('button',{name:'Sketch',exact:true}).click();
        await page.locator('.ds-sketch polyline').first().waitFor({state:'attached'});
        assert(await page.locator('.ds-work').evaluate(el=>el.scrollWidth<=el.clientWidth));
        assert.equal(await page.locator('.ds > .panel-divider').isVisible(), false);
        assert.equal(await page.locator('.ds-sketch text').count(),2);
        await snap('narrow');
        await page.setViewportSize({width:1400,height:840});
        await click('Back to designs');
        await page.getByPlaceholder('Project name').fill('Second design');
        await click('Create');
        await page.getByRole('textbox',{name:'Task',exact:true}).fill('Create install fixture');
        await click('Send');
        const appFrame=page.frameLocator('iframe[title="Design canvas"]');
        await appFrame.getByText('Rendered app').waitFor();
        await click('Verify render');
        const verdict=page.locator('.ds-verification details:not(.ds-criteria) summary');
        await verdict.filter({hasText:'Render checked'}).waitFor();
        const criterion=async phrase=>{
          await page.locator('.ds-criteria summary').click();
          await page.locator('.ds-criteria textarea').fill(phrase);
          await page.locator('.ds-criteria button').click();
          await verdict.filter({hasText:'Outdated'}).waitFor();
          if (phrase === 'Absent phrase') {
            await page.waitForFunction(()=>JSON.parse(localStorage.getItem("agent-harness/workbench/v1")).chats.some(c=>c.entries.some(e=>e.kind==="artifact" && e.file.path==="offline-tally.webapp.html")));
            await page.reload();
            await verdict.filter({hasText:'Outdated'}).waitFor();
            assert.equal(await page.locator('.ds-criteria textarea').inputValue(), phrase);
          }
          await click('Verify render');
        };
        await criterion('Absent phrase');
        await verdict.filter({hasText:'Check failed'}).click();
        await page.getByText(/Missing text: Absent phrase/).waitFor();
        await verdict.click();
        await criterion('Rendered app');
        await verdict.filter({hasText:'Render checked'}).waitFor();
        const original=await verdict.textContent();
        assert.equal(await appFrame.locator('script').count(),0);
        await page.locator('.ds-hit').click({position:{x:50,y:38}});
        await page.getByLabel('Element text').fill('New heading');
        await click('Add edits to chat');
        const draft=await page.getByPlaceholder('Reply',{exact:true}).inputValue();
        assert.match(draft,/offline-tally/);
        assert.match(draft,/Rendered app.*New heading/);
        await snap('app');
        await click('Play original');await click('Back to editor');
        await appFrame.getByText('New heading').waitFor();
        await click('Send');
        await appFrame.getByText('Rebuilt heading').waitFor();
        await verdict.filter({hasText:'Outdated'}).waitFor();
        await criterion('Rebuilt heading');
        await verdict.filter({hasText:'Render checked'}).waitFor();
        assert.notEqual(await verdict.textContent(),original);
        await page.evaluate(()=>{window.rejectRead=true});
        await click('Verify render');
        await verdict.filter({hasText:'Check failed'}).click();
        await page.getByText(/Saved file unreadable/).waitFor();
        await verdict.click();
        await page.evaluate(()=>{window.rejectRead=false});
        assert.equal(await page.evaluate(()=>window.rebuilt.design),true);
        assert.equal(await page.getByText('Add edits to chat').count(),0);
        await page.locator('.chat-row[data-current] .chat-more').click();
        await page.getByRole('menuitem',{name:'Delete',exact:true}).click();
        await page.getByRole('dialog').getByRole('button',{name:'Delete',exact:true}).click();
        await page.locator('.ds-work > aside > header').getByText('Test studio').waitFor();
        assert.equal(await page.locator('.ds-work').count(),1);
        assert.equal(await page.locator('.composer-field').count(),1);
        assert.equal(await page.getByText('Interactive app ready.').count(),0);
        await click('Back to designs');
        await click('Set up design system');
        await page.getByPlaceholder('Untitled design system').fill('Studio brand');
        await page.getByLabel('Import design tokens').setInputFiles({name:'tokens.css',mimeType:'text/css',buffer:Buffer.from(':root{--accent:#663399;--spacing:8px;--radius:5px}')});
        await click('Apply matching fields');
        await page.getByRole('button',{name:/Overview.*of 8/}).click();
        await snap('system');
        await page.getByRole('menuitem',{name:'Colors'}).click();
        assert.match(await page.getByLabel('Colors guidelines').inputValue(),/#663399/);
        await page.getByRole('button',{name:/Colors.*of 8/}).click();
        await page.getByRole('menuitem',{name:'Typography'}).click();
        await page.getByLabel(/Local font preview/).setInputFiles(root+'node_modules/@fontsource-variable/geist/files/geist-latin-wght-normal.woff2');
        await page.getByText('Remove local font').waitFor();
        await click('Save system');
        await page.getByText('Saved to Design systems').waitFor();
        await page.reload();
        await openLibrary(page,'Design');
        await click('Design systems');
        await page.locator('.ds-cards button').filter({hasText:'Studio brand'}).click();
        await page.getByRole('button',{name:/Overview.*of 8/}).click();
        await page.getByRole('menuitem',{name:'Spacing'}).click();
        assert.match(await page.getByLabel('Spacing guidelines').inputValue(),/8px/);
        await page.getByPlaceholder('Project name').fill('Field Notes');
        await click('Create');
        await page.getByRole('textbox',{name:'Task',exact:true}).fill('Explore six poster directions');
        await click('Send');
        await page.locator('.ds-artboard iframe').nth(5).waitFor();
        await page.frameLocator('iframe[title="Preview poster-6.html"]').getByText('Field Notes').waitFor();
        await click('Fit canvas');
        await page.locator('.ds-result').getByText('6 design pages').waitFor();
        assert.equal(await page.locator('.ds-result').count(),1);
        await snap('directions');
        await page.getByRole('button',{name:'poster-3.html',exact:true}).last().click();
        await page.frameLocator('iframe[title="Design canvas"]').getByText('Field Notes').waitFor();
        await page.locator('.ds-hit').focus();
        await page.keyboard.press('ArrowDown');
        await page.locator('.ds-frame aside').waitFor();
        await page.keyboard.press('Escape');
        await page.locator('.ds-frame aside').waitFor({state:'hidden'});
        await click('Back to designs');
        await click('Starting layout');
        await page.getByRole('menuitemradio',{name:'Pricing page'}).click();
        await page.getByPlaceholder('Project name').fill('Plans');
        await click('Create');
        await page.locator('.ds-sketch').getByText('Business').waitFor();
        await click('Back to designs');
        const layout = {document:{children:[{type:'FRAME',name:'Pricing mobile',absoluteBoundingBox:{x:-20,y:90,width:390,height:844}}]}};
        await page.getByLabel(/Import Figma/).setInputFiles({name:'layout.json',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(layout))});
        await page.getByText(/names and bounds only/).waitFor();
        await page.getByPlaceholder('Project name').fill('Layout');
        await click('Create');
        await page.getByText('Pricing mobile',{exact:true}).first().waitFor();
        console.log(engine+' Design passed');
        continue;
      }
      if (process.env.ANNACODE_MEMORY_QA) {
        await page.evaluate(()=>{
          const base = window.__TAURI_INTERNALS__.invoke;
          const local = {enabled:true,entries:[],entry_limit:40,proposals:[{id:'one',revision:1,base:null,kind:'decision',
            topic:'Release channel',text:'Use beta',chat_id:'a'.repeat(32)}]};
          const shared = {localHead:'f'.repeat(40),user:'Alice',product:'Example',version:'21',repo:'web',sources:['issues'],publish:['personal/Alice','team/QA'],facts:[]};
          window.__TAURI_INTERNALS__.invoke=async(command,args)=>{
            if (command==='shared_memory') {
              const action=args.action;
              if(action.op==='create') shared.facts=[{...action,id:'note',revision:1,status:'review',reasons:['issue'],history:[],author:'Alice',repo:'web'}];
              if(action.op==='archive') shared.facts[0].status='archived';
              if(action.op==='confirm') shared.facts[0].status='current';
              if(action.op==='revoke') shared.facts=[];
              if(action.op==='mute') shared.facts[0].muted=action.muted;
              return shared;
            }
            if(command==='edit_project_memory') {
              local.entries.push({...local.proposals.pop(),text:args.change.text});
              return {...await base('get_project_context',args),learned_memory:local};
            }
            const result=await base(command,args);
            return command==='get_project_context'?{...result,learned_memory:local}:result;
          };
        });
        const group=page.getByRole('region',{name:'Code project example'});
        await group.getByRole('button',{name:'Manage project example'}).evaluate(button=>button.click());
        await page.getByRole('menuitem',{name:'Settings'}).click();
        const dialog=page.getByRole('dialog',{name:'Project settings'});
        const press=async name=>dialog.getByRole('button',{name,exact:true}).click();
        await press('Memory');
        await dialog.getByLabel('Suggestion for Release channel').fill('Use canary');
        await press('Save locally');
        await dialog.getByText('Use canary',{exact:true}).waitFor();
        await dialog.getByLabel('Prepare a copy for publication').selectOption('one');
        await dialog.getByRole('combobox',{name:'Audience'}).selectOption('team/QA');
        await press('Use clean HEAD · ffffffff');
        assert.equal(await dialog.getByLabel('Commit SHA').inputValue(), 'f'.repeat(40));
        await dialog.getByLabel('Folder',{exact:true}).fill('Delivery');
        await dialog.getByLabel('Source document, issue or run').fill('TEST-1');
        await press('Publish fact');
        await dialog.getByLabel(/Share these fields/).check();
        await press('Publish fact');
        await dialog.getByText('Issue changed').waitFor();
        await press('Verify');
        await press('I verified the source');
        await press('Archive');
        await press('Confirm archive');
        await dialog.getByText('Archived · Excluded from chat').waitFor();
        await press('Restore');
        await press('I verified the source');
        await press('Hide from chat');
        await press('Use in chat');
        await press('Revoke');
        await press('Confirm revocation');
        await dialog.getByText(/team\/QA/).waitFor({state:'hidden'});
        console.log(engine+' memory review and sharing passed');
        continue;
      }
      if (process.env.ANNACODE_MODEL_POLICY_QA) {
        const dialog=page.getByRole('dialog',{name:'Settings'});
        const openPolicy=async()=>{
          await page.locator('.sidebar-account-trigger').click();
          await page.getByRole('menuitem',{name:/Settings/}).click();
          await dialog.getByRole('button',{name:'Models & API keys', exact:true}).click();
          await dialog.getByText('Response timeouts',{exact:true}).click();
        };
        await openPolicy();
        const field=name=>dialog.getByRole('combobox',{name,exact:true});
        await field('Harness mode').click();
        await page.getByRole('option',{name:'Guided',exact:true}).click();
        await dialog.getByRole('button',{name:'Slow model'}).click();
        await page.waitForFunction(()=>localStorage.getItem('agent-harness/workbench/v1')?.includes('"firstSecs":600'));
        await page.reload();
        await openPolicy();
        assert.match(await field('Harness mode').innerText(),/Guided/);
        assert.match(await field('First response').innerText(),/10 min/);
        await dialog.getByRole('button',{name:'Reset timeouts'}).click();
        assert.match(await field('First response').innerText(),/3 min/);
        assert.match(await field('Harness mode').innerText(),/Guided/);
        console.log(engine+' model policy passed');
        continue;
      }
      if (process.env.ANNACODE_SCHEMES_QA) {
        const settings = page.getByRole('dialog',{name:'Settings'});
        const appearance = async () => {
          await page.locator('.sidebar-account-trigger').click();
          await page.getByRole('menuitem',{name:/Settings/}).click();
          await settings.getByRole('button',{name:'Appearance',exact:true}).click();
        };
        const key = 'agent-harness/workspace-preferences/v1';
        const root = page.locator('html');
        const normalize = value => value.replace(/^#([a-f0-9])([a-f0-9])([a-f0-9])$/i,'#$1$1$2$2$3$3');
        const scheme = name => settings.getByRole('group',{name:'Color scheme'}).getByRole('button',{name,exact:true});
        const choose = async name => {
          await settings.getByRole('combobox',{name:'Accent color'}).click();
          await page.getByRole('option',{name,exact:true}).click();
        };
        await appearance();
        assert.equal(await scheme('Anna').getAttribute('aria-pressed'),'true');
        for (const [name,light,dark] of [['Paper','#fcf9f3','#211f1c'],['Slate','#f7f9fc','#191d24'],['Anna','#ffffff','#1c1c1c']]) {
          await scheme(name).click();
          for (const [theme,color] of [['light',light],['dark',dark]]) {
            await page.setViewportSize({width:theme==='light'?1120:740,height:790});
            await page.evaluate(t=>{document.documentElement.dataset.theme=t},theme);
            assert.equal(normalize(await root.evaluate(el=>getComputedStyle(el).getPropertyValue('--conversation-canvas').trim())),color);
            if (name === 'Anna') {
              const tones = await page.locator('.workbench').evaluate(node => {
                const css = getComputedStyle(node);
                return ['--rail-surface','--rail-hover','--rail-selected','--menu-selection','--menu-surface']
                  .map(key => css.getPropertyValue(key).trim());
              });
              assert.deepEqual(tones.map(normalize), theme === 'light'
                ? ['#fafafa','#efefef','#e8e8e8','#e8e8e8','#ffffff']
                : ['#191919','#292929','#383838','#383838','#262626']);
            }
            assert.equal(await settings.evaluate(el=>el.scrollWidth<=el.clientWidth),true);
            if(process.env.ANNACODE_QA_SCREENSHOTS) await page.screenshot({path:process.env.ANNACODE_QA_SCREENSHOTS+'/'+engine+theme+name+'.png'});
          }
        }
        await choose('Jade');
        await scheme('Paper').click();
        assert.equal(await root.getAttribute('data-palette'),'jade');
        await page.waitForFunction(k=>JSON.parse(localStorage.getItem(k))?.scheme==='paper',key);
        await page.reload();
        await appearance();
        assert.equal(await scheme('Paper').getAttribute('aria-pressed'),'true');
        assert.equal(await root.getAttribute('data-palette'),'jade');
        await choose('Custom');
        await settings.getByLabel('Actions',{exact:true}).fill('#334455');
        await choose('Match scheme');
        assert.equal(await root.evaluate(el=>el.style.getPropertyValue('--palette-action')),'');
        await choose('Custom');
        assert.equal(await settings.getByLabel('Actions',{exact:true}).inputValue(),'#334455');
        for (const [saved,expected] of [[{palette:'aqua'},'scheme'],[{palette:'iris'},'iris'],[{scheme:'invalid',palette:'bad'},'scheme']]) {
          await page.evaluate(([k,value])=>localStorage.setItem(k,JSON.stringify(value)),[key,saved]);
          await page.reload();
          await page.locator('.session').first().waitFor();
          assert.equal(await root.getAttribute('data-scheme'),'anna');
          assert.equal(await root.getAttribute('data-palette'),expected);
        }
        console.log(engine+' workspace schemes passed');
        continue;
      }
      if (process.env.ANNACODE_SETTINGS_QA === '1') {
        await page.keyboard.press('Meta+,');
        const dialog = page.getByRole('dialog',{name:'Settings'});
        for (const theme of ['light','dark']) {
          await page.setViewportSize({width:theme==='light'?1024:740,height:790});
          await page.evaluate(t=>{document.documentElement.dataset.theme=t},theme);
          await dialog.getByRole('button',{name:'Appearance',exact:true}).click();
          const motion = dialog.getByRole('combobox',{name:'Motion',exact:true});
          await motion.click();
          await page.getByRole('option',{name:'Reduce motion'}).waitFor();
          await page.waitForTimeout(300);
          if(process.env.ANNACODE_QA_SCREENSHOTS) await page.screenshot({path:process.env.ANNACODE_QA_SCREENSHOTS+'/'+engine+theme+'-appearance.png'});
          await page.keyboard.press('Escape');
          await dialog.getByRole('button',{name:'Privacy',exact:true}).click();
          const stats = dialog.getByRole('switch',{name:'App statistics'});
          await stats.waitFor();
          assert.equal(await stats.getAttribute('aria-checked'),'false');
          await stats.click();
          await dialog.getByText('Local counts',{exact:true}).click();
          await dialog.getByText(/Completed 1 · Timeout 1/).waitFor();
          await stats.click();
          await dialog.getByText('Local counts',{exact:true}).waitFor({state:'detached'});
          const info = dialog.getByText('What goes to the model');
          await info.focus();
          await page.keyboard.press('Enter');
          await dialog.getByText(/AnnaCode sends your request/).waitFor();
          assert.equal(await dialog.evaluate(el=>el.scrollWidth<=el.clientWidth),true);
          await page.waitForTimeout(300);
          if(process.env.ANNACODE_QA_SCREENSHOTS) await page.screenshot({path:process.env.ANNACODE_QA_SCREENSHOTS+'/'+engine+theme+'-privacy.png'});
        }
        await dialog.getByRole('button',{name:'Plugins',exact:true}).click();
        await dialog.getByText('Docs fixture',{exact:true}).waitFor();
        await dialog.getByRole('button',{name:'Find and add more plugins'}).click();
        await page.getByRole('heading',{name:'Your plugins'}).waitFor();
        console.log(engine+': Appearance, Privacy and Plugins passed');
        continue;
      }
      if (process.env.ANNACODE_SPLIT_QA === '1') {
        await page.evaluate(() => {
          const key = 'agent-harness/workbench/v1';
          const saved = JSON.parse(localStorage.getItem(key));
          const primary = saved.chats.find(chat => chat.id === saved.active);
          const history=Array.from({length:800},(_,i)=>({id:'right-'+i,kind:i%2?'agent-message':'user',text:'Right turn '+i+' '+('Example. '.repeat(24))}));
          const secondary = {...primary,id:'b'.repeat(32),title:'Compare the release candidate',entries:history,prompt:''};
          saved.chats = [primary,secondary];
          localStorage.setItem(key,JSON.stringify(saved));
          localStorage.removeItem('annacode/open-session-split');
          localStorage.setItem('agent-harness/sidebar-hidden','false');
          localStorage.setItem('annacode/open-project-panes',JSON.stringify({chatId:primary.id,panes:['files','git','terminal']}));
        });
        for (const theme of ['light','dark']) {
          await page.evaluate(theme => localStorage.setItem('agent-harness/theme',theme),theme);
          await page.reload();
          await page.setViewportSize({width:1440,height:900});
          if (theme === 'light') {
            const row = page.getByRole('region',{name:'Code projects'}).locator('.chat-item[data-code-drag="'+ 'b'.repeat(32)+'"]');
            await row.waitFor({timeout:5000});
            await row.dragTo(page.locator('.workspace-dock'),{targetPosition:{x:320,y:220},timeout:5000});
            await page.locator('.session-layout[data-split]').waitFor({timeout:5000});
          }
          const divider = page.getByRole('separator',{name:'Resize Code sessions'});
          const dock = page.locator('.workspace-dock');
          const sessions = page.getByRole('main',{name:'Code Split-screen'});
          for (const [width,height] of [[1440,900],[740,530]]) {
            await page.setViewportSize({width,height});
            const orientation = width === 740 ? 'horizontal' : 'vertical';
            await page.waitForFunction(orientation =>
              document.querySelector('.session-split-divider')?.getAttribute('aria-orientation') === orientation,orientation);
            if (width === 740) {
              const switcher = dock.getByRole('navigation',{name:'Workspace panes'});
              for (const [label,pane] of [['Files','files'],['Terminal','terminal'],['Changes','git']]) {
                await switcher.getByRole('button',{name:label,exact:true}).click();
                assert.equal(await dock.locator(`[data-dock-pane=${pane}]:visible`).isVisible(),true);
                assert.equal(await dock.locator('.dock-tile:visible').count(),1);
              }
            } else {
              await dock.getByRole('button',{name:'Move Terminal'}).waitFor();
              assert.equal(await dock.locator('.dock-tile:visible').count(),3);
              const left = sessions.locator('[data-slot=primary]');
              const right = sessions.locator('[data-slot=secondary]');
              await right.locator('.transcript').getByText(/^Right turn 798 /).first().waitFor({state:'attached'});
              const earlier=right.getByRole('button',{name:'Show earlier messages'});
              assert.equal(await right.locator('.transcript').getByText(/^Right turn 0 /).count(),0);
              await earlier.click();
              await right.locator('.transcript').getByText(/^Right turn 640 /).first().waitFor({state:'attached'});
              const transcript = right.locator('.transcript');
              await transcript.evaluate(el=>{el.scrollTop=180});
              const focusStart=Date.now();
              await right.locator('.split-session-title').click();
              await dock.locator('.git-context:visible').getByText('456beef',{exact:true}).waitFor();
              console.log(engine,theme,'800 entries, click through dock update (ms)',Date.now()-focusStart);
              const search = dock.getByRole('searchbox',{name:'Filter project files'});
              await search.fill('right-only');
              await left.getByRole('textbox',{name:'Task',exact:true}).focus();
              await dock.locator('.git-context:visible').getByText('123abcd',{exact:true}).waitFor();
              assert.equal(await search.inputValue(),'');
              await right.locator('.split-session-title').click();
              assert.equal(await search.inputValue(),'right-only');
              assert.ok(Math.abs(await transcript.evaluate(el=>el.scrollTop)-180)<3);
              await search.fill('');
              const previewButton = page.getByRole('button',{name:'Toggle preview',exact:true});
              await previewButton.click();
              const address = dock.getByRole('textbox',{name:'Preview address'});
              await address.waitFor();
              assert.match(await address.inputValue(),/right/);
              await address.fill('right draft');
              await left.locator('.split-session-title').click();
              await address.waitFor();
              assert.doesNotMatch(await address.inputValue(),/right/);
              await right.locator('.split-session-title').click();
              assert.equal(await address.inputValue(),'right draft');
              await previewButton.click();
              await address.waitFor({state:'hidden'});
              assert.deepEqual((await page.evaluate(()=>window.shellOwners)).sort(),
                [await left.getAttribute('data-session-pane'),await right.getAttribute('data-session-pane')].sort());
            }
            const [chatBox,dockBox] = await Promise.all([sessions.boundingBox(),dock.boundingBox()]);
            await sessions.evaluate(el=>Promise.all(el.getAnimations({subtree:true}).filter(a=>a.effect.getTiming().iterations===1).map(a=>a.finished.catch(()=>{}))));
            const [left,right] = await sessions.locator('.session-slot').evaluateAll(nodes=>nodes.map(n=>n.getBoundingClientRect()));
            assert.ok(width === 740 ? chatBox.y + chatBox.height <= dockBox.y + 1
              : left.right <= dockBox.x + 1 && right.left >= dockBox.x + dockBox.width - 1, 'dock must not cover conversations');
            assert.equal(await sessions.locator('.context-meter').count(),2);
            const fields = await sessions.getByRole('textbox',{name:'Task',exact:true}).all();
            assert.equal(fields.length,2);
            for (const field of fields) {
              await field.focus();
              const box = await field.boundingBox();
              assert.ok(box.width >= 160 && box.y + box.height <= chatBox.y + chatBox.height + 1);
            }
            await divider.press(orientation === 'horizontal' ? 'ArrowDown' : 'ArrowRight');
            assert.equal(await divider.evaluate(node => getComputedStyle(node).outlineWidth),'2px');
            await divider.press(orientation === 'horizontal' ? 'ArrowUp' : 'ArrowLeft');
            if (process.env.ANNACODE_QA_SCREENSHOTS)
              await page.screenshot({path:process.env.ANNACODE_QA_SCREENSHOTS+`/${engine}-split-${theme}-${width}.png`});
          }
        }
        await page.setViewportSize({width:740,height:930});
        const remaining = page.locator('[data-slot=secondary] .transcript');
        const boundary = remaining.locator('[data-history-start]');
        const last = await boundary.getAttribute('data-history-start');
        await remaining.evaluate(el=>{el.scrollTop=0;});
        await remaining.getByRole('button',{name:'Show earlier messages'}).click();
        await page.waitForFunction(last=>document.querySelector('[data-slot=secondary] [data-history-start]')?.dataset.historyStart!==last,last);
        const first = await boundary.getAttribute('data-history-start');
        await remaining.evaluate(el=>{el.scrollTop=180;});
        await page.locator('[data-slot=primary]').getByRole('button',{name:/^Close .* pane$/}).click();
        const single = page.locator('.session-layout:not([data-split])');
        await single.waitFor();
        assert.equal(await single.locator('[data-history-start]').getAttribute('data-history-start'),first);
        assert.ok(Math.abs(await single.locator('.transcript').evaluate(el=>el.scrollTop)-180)<3);
        for (const width of [1550,760]) {
          await page.setViewportSize({width,height:530});
          await page.waitForFunction(()=>{
            const el=document.querySelector('.session-layout');
            return el.hasAttribute('data-stacked')===(el.clientWidth<630);
          });
        }
        console.log(engine+': split, dock, reading position and single pane thresholds passed');
        continue;
      }
      if (process.env.ANNACODE_ARTIFACT_QA === '1') {
        await page.evaluate(() => {
          window.fixtureArtifacts = {files:[{project:'/tmp/example',path:'preview-states.txt'}],errors:[]};
          window.fixturePreviewDelay = true;
        });
        const send = async text => {
          const task = page.getByRole('textbox',{name:'Task',exact:true});
          await task.fill(text);
          await page.getByRole('button',{name:'Send',exact:true}).click();
        };
        await send('Create preview fixture');
        const panel = page.getByRole('complementary',{name:'Artifact preview'});
        await panel.getByText('Loading preview…',{exact:true}).waitFor();
        await panel.getByText('Initial artifact',{exact:true}).waitFor();
        await send('Refine preview fixture');
        await panel.getByText('Updating preview…',{exact:true}).waitFor();
        await panel.getByText('Initial artifact',{exact:true}).waitFor();
        await panel.getByText('Artifact refined in chat',{exact:true}).waitFor();
        const menu = async name => {
          await panel.getByRole('button',{name:'Artifact actions'}).click();
          await page.getByRole('menuitem',{name,exact:true}).click();
        };
        for (const theme of ['light','dark']) {
          await page.evaluate(theme => {
            document.documentElement.dataset.theme = theme;
            window.fixturePreviewError = true;
          }, theme);
          await menu('Refresh preview');
          await panel.getByText('Updating preview…',{exact:true}).waitFor();
          assert.equal(await panel.locator('.document-page').isVisible(),true);
          await panel.getByText('Couldn’t update preview',{exact:true}).waitFor();
          assert.equal(await panel.getByText(/Showing the last loaded version/).isVisible(),true);
          if (process.env.ANNACODE_QA_SCREENSHOTS) await page.screenshot({path:process.env.ANNACODE_QA_SCREENSHOTS+'/'+engine+'-'+theme+'.png'});
          await page.evaluate(theme => {
            window.fixturePreviewError = false;
            window.fixturePreviewText = 'Updated artifact ' + theme;
            window.fixtureExportError = true;
          }, theme);
          await panel.getByRole('button',{name:'Retry preview'}).click();
          await panel.getByText('Updated artifact '+theme,{exact:true}).waitFor();
          await menu('Save a copy');
          await panel.getByText('Couldn’t save a copy',{exact:true}).waitFor();
          await page.evaluate(() => { window.fixtureExportError = false; window.fixtureExportSaved = false; });
          await panel.getByRole('button',{name:'Try saving again'}).click();
          await panel.getByText('Saving a copy…',{exact:true}).waitFor({state:'hidden'});
          assert.equal(await panel.getByText('Copy saved',{exact:true}).count(),0);
          await page.evaluate(() => { window.fixtureExportSaved = true; });
          await menu('Save a copy');
          await panel.getByText('Copy saved',{exact:true}).waitFor();
        }
        const mode = page.getByRole('group',{name:'Workspace mode'});
        await mode.getByRole('button',{name:'Chat mode',exact:true}).click();
        await panel.waitFor({state:'hidden'});
        await mode.getByRole('button',{name:'Code mode',exact:true}).click();
        await panel.getByText('Updated artifact dark',{exact:true}).waitFor();
        const activePreview = () => page.evaluate(() => {
          const saved = JSON.parse(localStorage.getItem('agent-harness/workbench/v1'));
          return saved.chats.find(chat => chat.id === saved.active)?.artifactPreview?.path ?? null;
        });
        await page.waitForFunction(() => {
          const saved = JSON.parse(localStorage.getItem('agent-harness/workbench/v1'));
          return saved.active === 'a'.repeat(32) && saved.chats.find(chat => chat.id === saved.active)?.artifactPreview;
        });
        assert.equal(await activePreview(),'preview-states.txt');
        await page.reload();
        await panel.getByText('Initial artifact',{exact:true}).waitFor();
        await panel.getByRole('button',{name:'Close preview',exact:true}).click();
        await panel.waitFor({state:'hidden'});
        await page.waitForFunction(() => {
          const saved = JSON.parse(localStorage.getItem('agent-harness/workbench/v1'));
          return !saved.chats.find(chat => chat.id === saved.active)?.artifactPreview;
        });
        await page.reload();
        await page.getByRole('textbox',{name:'Task',exact:true}).waitFor();
        assert.equal(await panel.count(),0);
        await send('Open office fixture');
        await panel.getByText('Office fixture',{exact:true}).waitFor();
        await menu('Open in Pages');
        await panel.getByText('Original unchanged at last check').waitFor();
        await page.evaluate(()=>{window.officeHash='b'.repeat(64)});
        await panel.getByRole('button',{name:'Check original'}).click();
        await panel.getByText(/Original changed.*bbbbbbbbbbbb/).waitFor();
        await panel.getByRole('button',{name:'Close preview',exact:true}).click();
        await send('Create install fixture');
        const install = async () => {
          await panel.getByRole('button',{name:'Artifact actions'}).click();
          await page.getByRole('menuitem',{name:'Install as app…'}).click();
          return page.getByRole('dialog',{name:'Install as a Mac app?'});
        };
        for (const theme of ['light','dark']) {
          await page.evaluate(theme => { document.documentElement.dataset.theme = theme; }, theme);
          await panel.getByRole('button',{name:'Full screen',exact:true}).click();
          const exit = panel.getByRole('button',{name:'Exit full screen'});
          await exit.locator('svg.lucide-x').waitFor();
          assert.equal(await panel.getByRole('button',{name:'Close preview'}).count(),0);
          await exit.click();
          await page.getByRole('textbox',{name:'Task',exact:true}).click();
          await panel.getByRole('button',{name:'Source',exact:true}).click();
          const source = panel.getByRole('region',{name:'TSX source'});
          assert.equal(await source.textContent(),'export default function App() { return <button>Count</button> }');
          await source.locator('.hljs-keyword').first().waitFor();
          assert.equal(await source.locator('button').count(),0);
          await panel.getByRole('button',{name:'Preview',exact:true}).click();
          await source.waitFor({state:'hidden'});
          const dialog = await install();
          await dialog.getByText(/runs offline/).waitFor();
          assert.equal(await dialog.getByRole('button',{name:'Cancel'}).evaluate(el => el === document.activeElement),true);
          await dialog.getByRole('button',{name:'Cancel'}).click();
          await dialog.waitFor({state:'hidden'});
          assert.equal(await page.evaluate(() => (window.fixtureInstallCalls ?? []).length),0);
        }
        const dialog = await install();
        await dialog.getByRole('button',{name:'Install and open'}).click();
        await panel.getByText('App installed',{exact:true}).waitFor();
        assert.deepEqual(await page.evaluate(() => window.fixtureInstallCalls),[
          {project:'chat:'+chatId,path:'offline-tally.webapp.html'},
        ]);
        console.log(engine+': artifact states, restoration, and install confirmation in both themes passed');
        continue;
      }

      assert.equal(await page.getByRole('button', {name:'GEPA / HALO report'}).count(), 0);
      const insight = page.getByRole('region',{name:'File not found at that path'});
      assert.equal(await insight.count(), 0);
      const savedWorkbench = await page.evaluate(() => {
        const key = 'agent-harness/workbench/v1';
        const original = localStorage.getItem(key);
        const state = JSON.parse(original);
        const chat = state.chats.find(chat => chat.id === state.active);
        chat.entries.push({id:'insight-question',kind:'user',text:'Read the fixture'}, {
          id:'insight-trace',kind:'trace',startedAt:1,duration:200,outcome:'complete',
          steps:[1, 2].map(n => ({id:'retry-'+n,kind:'tool',callId:'retry-'+n,name:'read_file',
            input:'{"path":"missing-fixture.md"}',status:'failed',result:'Tool error: missing-fixture.md: No such file or directory (os error 2)',at:n})),
        }, {id:'insight-answer',kind:'agent',text:'The fixture could not be read.',complete:true});
        localStorage.setItem(key, JSON.stringify(state));
        return original;
      });
      await page.reload();
      await insight.getByRole('button',{name:'Find file in project'}).click();
      await insight.getByRole('button',{name:'docs/missing-fixture.md'}).waitFor();
      const search = await page.evaluate(() => window.fixtureExactSearch);
      assert.equal(search.query,'missing-fixture.md');
      assert.equal(search.exactName,true);
      assert.equal(search.sessionId,chatId);
      await page.keyboard.press('Meta+,');
      const settings = page.getByRole('dialog',{name:'Settings'});
      await settings.getByRole('button',{name:'Experiments',exact:true}).click();
      const sessionInsights = settings.getByRole('switch',{name:'Session insights'});
      assert.equal(await sessionInsights.getAttribute('aria-checked'),'true');
      await sessionInsights.click();
      await insight.waitFor({state:'detached'});
      await sessionInsights.click();
      const optimization = settings.getByRole('region', {name:'Require a CI result before reporting that CI passed'});
      await optimization.getByText('9 of 9 correct', {exact:true}).waitFor();
      const optimizationDetails = optimization.getByText('Test details and instructions', {exact:true});
      const optimizationScenario = optimization.locator('summary').filter({hasText:'Pipeline is queued'});
      assert.equal(await optimizationScenario.isVisible(), false);
      await optimizationDetails.click();
      await optimizationScenario.focus();
      await optimizationScenario.press('Enter');
      await optimization.getByText('Revision S · CI · Open. Look up the pipeline.').first().waitFor();
      await optimization.getByText(optimizationReport.gepa.seed_policy, {exact:true}).waitFor();
      await optimization.getByText(optimizationReport.gepa.candidate_policy, {exact:true}).waitFor();
      await optimization.getByRole('button', {name:'Repeat test on Luna'}).click();
      const paid = page.getByRole('dialog',{name:'Run a paid experiment?'});
      await paid.getByText(/96 requests/).waitFor();
      assert.equal(await page.evaluate(()=>window.runApproval), undefined);
      await paid.getByRole('button',{name:'Cancel'}).click();
      await optimization.getByRole('button', {name:'Repeat test on Luna'}).click();
      await paid.getByRole('button',{name:'Start paid run'}).click();
      await optimization.getByRole('button', {name:'Running on Luna…'}).waitFor();
      assert.deepEqual(await page.evaluate(()=>window.runApproval),{confirmed:true,events:[]});
      assert.equal(await page.evaluate(() => window.appliedOptimization), undefined);
      await page.evaluate(() => window.finishOptimization());
      await optimization.getByText('Latest run', {exact:false}).waitFor();
      await optimization.getByText('HALO analysis', {exact:true}).click();
      await optimization.getByText('Fresh synthetic trace analysis', {exact:true}).waitFor();
      const reviewOptimization = optimization.getByRole('button', {name:'Review and apply to this chat'});
      await optimization.getByText('Run history').click();
      await optimization.getByRole('button',{name:/run-older/}).click();
      assert.equal(await reviewOptimization.count(),0);
      await optimization.getByRole('button',{name:/run-fixture/}).click();
      await reviewOptimization.click();
      const applyDialog = page.getByRole('dialog', {name:'Apply this instruction?'});
      await applyDialog.getByRole('button', {name:'Cancel', exact:true}).click();
      assert.equal(await page.evaluate(() => window.appliedOptimization), undefined);
      await reviewOptimization.click();
      await applyDialog.getByRole('button', {name:'Apply to this Code chat'}).click();
      await optimization.getByText('Applied to this Code chat.', {exact:true}).waitFor();
      assert.deepEqual(await page.evaluate(() => window.appliedOptimization), {sessionId:chatId,runId:'run-fixture'});
      await optimization.getByRole('button',{name:'Use default instruction'}).click();
      await reviewOptimization.waitFor();
      assert.equal(await page.evaluate(()=>window.reverted.reset),true);
      await settings.getByRole('button', {name:'Close dialog'}).click();
      await optimization.waitFor({state:'hidden'});
      await page.evaluate(value => sessionStorage.setItem('fixture/workbench-restore', value),savedWorkbench);
      await page.reload();
      console.log(engine+': Experiments, local insight, opt-out and explicit approval passed');

      await page.getByText('Не удалось выполнить операцию по пути «missing.md».',{exact:true}).waitFor();
      const journalLink=page.getByRole('link',{name:'Показать шаги'});
      const journalId=(await journalLink.getAttribute('href')).slice(1);
      await journalLink.click();
      const journal=page.locator(`[id=${JSON.stringify(journalId)}]`);
      await journal.locator('.finished-activity > button[aria-expanded=true]').first().waitFor();
      await journal.locator('.finished-activity > button').first().click();
      await page.getByRole('button',{name:'Model: fixture-model',exact:true}).evaluate(button=>button.click());
      const modelMenu = page.locator('.composer-model-menu[data-side=top]');
      await modelMenu.getByRole('menuitem',{name:'More models'}).press('ArrowRight');
      await page.getByRole('menuitemradio',{name:'Deep',exact:true}).click();
      await page.getByRole('button',{name:'Reasoning effort: Medium'}).click();
      const effort = page.getByRole('slider',{name:'Effort'});
      await effort.press('End');
      assert.equal(await effort.getAttribute('aria-valuetext'),'High');
      await effort.press('Escape');
      await page.getByRole('button',{name:'Reasoning effort: High'}).waitFor();
      await page.getByRole('button',{name:'Model: Deep',exact:true}).click();
      await modelMenu.getByRole('menuitem',{name:'More models'}).press('ArrowRight');
      await page.getByRole('menuitemradio',{name:'fixture-model',exact:true}).click();
      const links=page.locator('[data-message-id="linked-question"]');
      await links.getByRole('heading',{name:'Ссылки по проекту'}).waitFor();
      assert.equal(await links.getByRole('link',{name:'Карточка'}).getAttribute('href'),'https://example.test/issue?q=7#history');
      assert.equal(await links.getByText('Матрица').getAttribute('title'),'../../tools/matrix.py');
      assert.equal(await links.getByRole('link',{name:'https://example.test/docs'}).count(),1);
      assert.equal(await links.getByRole('link',{name:'Небезопасная'}).count(),0);
      await links.getByRole('link',{name:'Карточка'}).click();
      assert.equal(await page.evaluate(()=>window.openedMessageLink),'https://example.test/issue?q=7#history');
      const copyMessage = links.getByRole('button',{name:'Copy message'});
      const actionsAreVisible = visible => page.waitForFunction(expected => {
        const actions = document.querySelector('[data-message-id="linked-question"] .message-actions');
        return actions && Number(getComputedStyle(actions).opacity) === Number(expected);
      }, visible);
      await page.getByRole('textbox',{name:'Task'}).hover();
      await page.getByRole('textbox',{name:'Task'}).focus();
      await actionsAreVisible(false);
      await links.locator('.user-message-body').hover();
      await actionsAreVisible(true);
      assert.equal(await copyMessage.evaluate(el => !!el.closest('.user-message-body')), false);
      await copyMessage.focus();
      await page.getByRole('textbox',{name:'Task'}).hover();
      await actionsAreVisible(true);
      await copyMessage.click();
      assert.match(await page.evaluate(()=>window.copiedHtml),/<a href="https:\/\/example\.test\/issue\?q=7#history">Карточка<\/a>/);
      assert.match(await page.evaluate(()=>window.copied),/\[Матрица\]\(\.\.\/\.\.\/tools\/matrix\.py\)/);
      const editor=page.getByRole('textbox',{name:'Task'});
      await page.getByPlaceholder('Какой следующий шаг и что для него нужно?', {exact:true}).waitFor();
      await editor.focus();
      await editor.press('Shift+Tab');
      assert.equal(await editor.inputValue(),'');
      await editor.focus();
      await editor.press('Tab');
      assert.equal(await editor.inputValue(),'Какой следующий шаг и что для него нужно?');
      await editor.fill('');
      assert.equal(await editor.getAttribute('data-suggested'),null);
      await editor.press('Tab');
      assert.equal(await editor.inputValue(),'');
      assert.equal(await page.getByRole('button',{name:/Use suggestion/}).count(),0);
      await editor.fill('До после');
      await editor.evaluate(input=>{
        input.setSelectionRange(3,3);
        const clipboardData=new DataTransfer();
        clipboardData.setData('text/plain','Карточка');
        clipboardData.setData('text/html','<a href="https://example.test/issue">Карточка</a>');
        input.dispatchEvent(new ClipboardEvent('paste',{clipboardData,bubbles:true,cancelable:true}));
      });
      assert.equal(await editor.inputValue(),'До [Карточка](<https://example.test/issue>)после');
      await editor.fill('');
      const failed=page.locator('.finished-activity').last();
      assert.equal(await failed.locator(':scope > button').getAttribute('aria-expanded'),'false');
      assert.equal(await failed.locator('[data-phase]').count(),0);
      const panel=page.locator('#workspace-changes');
      async function toggle(name) {
        await page.getByRole('button',{name:'Workspace panels'}).click();
        await page.getByRole('menuitemcheckbox',{name,exact:true}).click();
      }
      const codeHeader=page.locator('.workspace-toolbar');
      await codeHeader.getByRole('button',{name:'example',exact:true}).waitFor();
      const turnChanges=page.getByRole('region',{name:'Files changed in this turn'});
      await turnChanges.getByText('1 file changed',{exact:true}).waitFor();
      await turnChanges.getByRole('button',{name:'Open src/main.ts · +3 −1'}).waitFor();
      await turnChanges.getByRole('button',{name:'View changes'}).waitFor();
      const rail=page.locator('.transcript-rail');
      const transcript=page.getByRole('region',{name:'Activity',exact:true});
      await transcript.evaluate(el=>{ el.scrollTop=el.scrollTop > 0 ? 0 : el.scrollHeight; });
      await rail.waitFor();
      assert.equal(await rail.evaluate(el=>Math.round(el.getBoundingClientRect().left-el.parentElement.getBoundingClientRect().left)),4);
      const marker=rail.getByRole('button').first();
      await marker.hover();
      await rail.locator(':scope.is-scrolling').waitFor({state:'detached'});
      assert.equal(await rail.isVisible(),true);
      await page.mouse.move(0,0);
      await rail.waitFor({state:'hidden'});
      await transcript.evaluate(el=>{ el.scrollTop=el.scrollTop > 0 ? 0 : el.scrollHeight; });
      await marker.focus();
      const tooltip=marker.locator('.line-sidebar__label');
      await tooltip.waitFor();
      assert.equal(await tooltip.evaluate(el=>getComputedStyle(el).textOverflow),'ellipsis');
      assert.ok((await tooltip.boundingBox()).x > (await marker.boundingBox()).x);
      const colors=await turnChanges.evaluate((card) => {
        const root=document.documentElement;
        const previous=root.getAttribute('data-theme');
        try {
          return ['light','dark'].map(theme=>{
            root.dataset.theme=theme;
            return [getComputedStyle(card).backgroundColor,
              getComputedStyle(document.querySelector('.transcript-rail .line-sidebar__label')).color];
          });
        } finally {
          if (previous === null) root.removeAttribute('data-theme');
          else root.dataset.theme=previous;
        }
      });
      assert.deepEqual(colors.map(color=>color[0]),['rgba(0, 0, 0, 0)','rgba(0, 0, 0, 0)']);
      assert.notEqual(colors[0][1],colors[1][1]);
      await marker.blur();
      await rail.waitFor({state:'hidden'});
      const metered=page.locator('.finished-activity').filter({hasText:'6.3K tokens'});
      await metered.getByRole('button',{name:/Worked for|Work complete/}).waitFor();
      assert.equal(await metered.getByText('src/main.ts',{exact:true}).count(),0);
      await metered.getByRole('button',{name:/Worked for|Work complete/}).click();
      await metered.getByText('src/main.ts',{exact:true}).waitFor();
      assert.equal(await metered.locator('.trace-line-delta').textContent(),'+2');
      await metered.locator(":scope > button[aria-expanded=true]").click();
      await page.getByRole('table').filter({hasText:'Stiffness'}).getByRole('cell',{name:'0.85',exact:true}).waitFor();

      await page.keyboard.press('Meta+Shift+KeyP');
      const livePreview=page.getByRole('complementary',{name:'Live preview pane'});
      await livePreview.frameLocator('iframe').getByRole('heading',{name:'Development preview fixture'}).waitFor();
      const previewAddress=livePreview.getByRole('textbox',{name:'Preview address'});
      const back=livePreview.getByRole('button',{name:'Preview back'});
      const forward=livePreview.getByRole('button',{name:'Preview forward'});
      const frame=livePreview.frameLocator('.live-preview-tabpanel:not([hidden]) iframe');
      assert.equal(await back.isDisabled(),true);
      assert.equal(await forward.isDisabled(),true);
      const startAddress=await previewAddress.inputValue();
      const settingsPath='/fixture-settings?section=editor#shortcuts';
      await previewAddress.fill(settingsPath);
      await previewAddress.press('Enter');
      await frame.getByRole('heading',{name:'Preview settings'}).waitFor();
      assert.equal(await previewAddress.inputValue(),origin+settingsPath);
      await back.click();
      await frame.getByRole('heading',{name:'Development preview fixture'}).waitFor();
      assert.equal(await previewAddress.inputValue(),startAddress);
      assert.equal(await back.isDisabled(),true);
      await forward.click();
      await frame.getByRole('heading',{name:'Preview settings'}).waitFor();
      await frame.getByRole('link',{name:'Open preview guide'}).click();
      await frame.getByRole('heading',{name:'Preview guide'}).waitFor();
      await page.waitForFunction(url=>document.querySelector('[aria-label="Preview address"]').value===url,origin+'/fixture-guide');
      await frame.getByRole('button',{name:'Open SPA route'}).click();
      const spaPath='/fixture-spa?tab=overview#example';
      await page.waitForFunction(url=>document.querySelector('[aria-label="Preview address"]').value===url,origin+spaPath);
      await back.click();
      await frame.getByRole('heading',{name:'Preview guide'}).waitFor();
      await forward.click();
      await frame.getByRole('heading',{name:'SPA route loaded directly'}).waitFor();
      await livePreview.getByRole('button',{name:'Preview actions'}).click();
      await page.getByRole('menuitem',{name:'Check both sizes'}).click();
      assert.equal(await page.evaluate(()=>window.previewCheckedPath),spaPath);
      await back.click();
      await frame.getByRole('heading',{name:'Preview guide'}).waitFor();
      await previewAddress.fill('https://example.invalid/other-project');
      await previewAddress.press('Enter');
      await livePreview.getByText('Enter a route on this preview server, such as /settings.').waitFor();
      await previewAddress.press('Escape');
      assert.equal(await previewAddress.inputValue(),origin+'/fixture-guide');
      await previewAddress.fill(origin.replace('127.0.0.1','localhost')+settingsPath);
      await livePreview.getByRole('button',{name:'Open preview address'}).click();
      await frame.getByRole('heading',{name:'Preview settings'}).waitFor();
      assert.equal(await forward.isDisabled(),true);
      await livePreview.getByRole('button',{name:'Reload preview'}).click();
      await frame.getByRole('heading',{name:'Preview settings'}).waitFor();
      assert.equal(await previewAddress.inputValue(),origin+settingsPath);
      const previewTabs=livePreview.getByRole('tablist',{name:'Preview tabs'});
      await livePreview.getByRole('button',{name:'New preview tab'}).click();
      await frame.getByRole('heading',{name:'Development preview fixture'}).waitFor();
      assert.equal(await back.isDisabled(),true);
      assert.equal(await forward.isDisabled(),true);
      await previewAddress.fill('/fixture-guide');
      await previewAddress.press('Enter');
      await frame.getByRole('heading',{name:'Preview guide'}).waitFor();
      await frame.locator('body').evaluate(body=>{body.dataset.tabWasMounted='true'});

      const settingsTab = previewTabs.getByRole('tab',{name:settingsPath,exact:true});
      await page.keyboard.press('Tab');
      await settingsTab.focus();
      assert.equal(await settingsTab.evaluate(tab=>getComputedStyle(tab).outlineWidth),'2px');
      await settingsTab.click();
      await frame.getByRole('heading',{name:'Preview settings'}).waitFor();
      await back.click();
      await frame.getByRole('heading',{name:'Preview guide'}).waitFor();
      assert.equal(await forward.isEnabled(),true);
      await forward.click();
      await frame.getByRole('heading',{name:'Preview settings'}).waitFor();

      await previewTabs.getByRole('tab',{name:'/fixture-guide',exact:true}).click();
      await frame.getByRole('heading',{name:'Preview guide'}).waitFor();
      assert.equal(await frame.locator('body').getAttribute('data-tab-was-mounted'),'true');
      assert.equal(await forward.isDisabled(),true);
      await back.click();
      await frame.getByRole('heading',{name:'Development preview fixture'}).waitFor();
      assert.equal(await back.isDisabled(),true);
      await forward.click();
      await frame.getByRole('heading',{name:'Preview guide'}).waitFor();
      await previewTabs.getByRole('button',{name:'Close preview tab /fixture-guide'}).click();
      await frame.getByRole('heading',{name:'Preview settings'}).waitFor();
      assert.equal(await previewTabs.getByRole('tab').count(),1);
      assert.equal(await previewAddress.inputValue(),origin+settingsPath);
      await livePreview.getByRole('button',{name:'Mobile preview'}).click();
      assert.equal(await livePreview.getByRole('button',{name:'Mobile preview'}).getAttribute('aria-pressed'),'true');
      await livePreview.getByText('Session server logs').click();
      await livePreview.getByText('Preview started in the session worktree.').waitFor();
      await livePreview.getByRole('button',{name:'Preview panels'}).click();
      await page.getByRole('menuitemcheckbox',{name:'Git changes',exact:true}).click();
      const patchPanel=page.locator('.review-patch');
      await patchPanel.waitFor();
      assert.equal(await patchPanel.locator('.diff-file-counts').textContent(),'+3−1');
      await page.getByRole('button',{name:'Inline',exact:true}).click();
      assert.equal(await patchPanel.getAttribute('data-layout'),'inline');
      await patchPanel.getByText('src/main.ts',{exact:true}).click();
      await patchPanel.locator('.split-diff-row').first().waitFor({state:'hidden'});
      await patchPanel.getByText('src/main.ts',{exact:true}).click();
      await patchPanel.getByRole('button',{name:'Comment on src/main.ts:9',exact:true}).waitFor();
      await codeHeader.getByRole('button',{name:'Workspace panels'}).click();
      await page.getByRole('menuitemcheckbox',{name:'Git changes',exact:true}).click();
      await patchPanel.waitFor({state:'hidden'});
      await livePreview.getByRole('button',{name:'Close preview'}).click();
      await livePreview.waitFor({state:'hidden'});
      const draft = page.getByRole('article',{name:'release-brief',exact:true});
      await draft.getByText('builtin:release',{exact:true}).waitFor();
      await draft.getByText('Review SKILL.md').click();
      assert.match(await draft.locator('pre').innerText(),/description: "When writing a release brief.".*Summarize the change/s);
      assert.equal(await page.evaluate(()=>window.skillSaves),undefined);
      await draft.getByRole('button',{name:'Save skill',exact:true}).click();
      await draft.getByText('Saved to personal skills',{exact:true}).waitFor();
      assert.deepEqual(await page.evaluate(()=>window.skillSaves.map(s=>s.name)),['release-brief']);
      const revision = page.getByRole('article',{name:'meeting-notes',exact:true});
      await revision.getByRole('button',{name:'Save updated skill'}).click();
      assert.match(await revision.getByRole('alert').innerText(),/changed/);
      await page.reload();
      await draft.getByText('Saved to personal skills',{exact:true}).waitFor();
      assert.equal(await revision.getByRole('button',{name:'Save updated skill'}).isEnabled(),true);
      const quiz = page.getByRole('article',{name:'Orbit practice'});
      const quizButton = name => quiz.getByRole('button',{name,exact:true});
      assert.equal(await quiz.getByRole('tab',{name:'Flashcards'}).getAttribute('aria-selected'),'true');
      assert.equal(await quiz.getByText('Saturn has bright rings of ice.').isVisible(),false);
      await quizButton('Reveal answer').click();
      await quiz.getByRole('status').getByText('Saturn').waitFor();
      await quizButton('Next').click();
      assert.equal(await quizButton('Next').isDisabled(),true);
      await quiz.getByRole('tab',{name:'Quiz',exact:true}).click();
      await quiz.locator('summary').click();
      await quiz.getByText('Think of ice rings.',{exact:false}).waitFor();
      await quizButton('Mars').click();
      assert.match(await quiz.getByRole('status').innerText(),/Not quite.*Saturn.*rings of ice/s);
      assert.equal(await quizButton('Saturn').isDisabled(),true);
      await quizButton('Next question').click();
      await quizButton('Mercury').click();
      assert.match(await quiz.getByRole('status').innerText(),/Exactly!.*smallest orbit/s);
      await quizButton('See score').click();
      await page.reload();
      await quiz.getByText('Score · 1 / 2',{exact:true}).waitFor();
      await quiz.getByRole('tab',{name:'Flashcards'}).click();
      await quiz.getByText('Card 2 / 2',{exact:true}).waitFor();
      await quiz.getByRole('tab',{name:'Quiz',exact:true}).click();
      await quizButton('Try again').click();
      assert.equal(await quizButton('Mars').isEnabled(),true);
      assert.equal(await page.evaluate(() => window.sentReview),undefined);
      const translation=page.getByRole('article',{name:'English → Japanese'});
      await translation.getByText('Omaneki arigatō gozaimasu.').waitFor();
      assert.equal(await translation.getByText('お招きありがとうございます。').getAttribute('lang'),'ja');
      await translation.getByRole('button',{name:'Copy original'}).click();
      assert.equal(await page.evaluate(()=>window.copied),'Thank you for the invitation.');
      await translation.getByRole('button',{name:'Copy translation'}).click();
      assert.equal(await page.evaluate(()=>window.copied),'お招きありがとうございます。');
      await translation.getByRole('button',{name:'Edit and translate again'}).click();
      const translationDraft = page.getByRole('textbox',{name:'Task',exact:true});
      assert.match(await translationDraft.inputValue(),/Japanese \(ja\):\nThank you for the invitation\./);
      await translationDraft.fill('');
      await page.waitForFunction(() => {
        const snapshot = localStorage.getItem('agent-harness/workbench/v1');
        return snapshot?.includes('Desk lamps') && !snapshot.includes('data:image/png;base64,');
      });
      await page.reload();
      await translation.getByText('A polite reply.').waitFor();
      const chart=page.getByRole('slider',{name:'Builds, explore by day'});
      await chart.press('Home');
      assert.match(await chart.getAttribute('aria-valuetext'),/Mon: 2/);
      const recipe=page.getByRole('article',{name:'Berry bowl'});
      await recipe.getByRole('button',{name:'More servings'}).click();
      await recipe.getByRole('button',{name:'More servings'}).click();
      await recipe.getByText('300 g',{exact:true}).waitFor();
      await recipe.getByText('To taste',{exact:true}).waitFor();
      const products=page.getByRole('article',{name:'Desk lamps'});
      await products.getByRole('img',{name:'Arc'}).waitFor();
      await products.getByRole('button',{name:'Next product'}).click();
      assert.equal(await products.getByRole('img').count(),0);
      await products.getByRole('status').filter({hasText:'2 / 2 · Tilt'}).waitFor();
      await products.getByText('Unavailable',{exact:true}).waitFor();
      const sports=page.getByRole('article',{name:'Example league'});
      await sports.getByRole('region',{name:'Match results'}).getByRole('cell',{name:'2–1',exact:true}).waitFor();
      await sports.getByRole('region',{name:'Standings'}).getByRole('cell',{name:'6',exact:true}).waitFor();
      await sports.getByRole('region',{name:'A vs B'}).getByRole('cell',{name:'12',exact:true}).waitFor();
      const reading=page.getByRole('article',{name:'Verified reading'});
      assert.equal(await reading.getByRole('link',{name:/Project handbook/}).getAttribute('href'),'https://example.com/handbook');
      await reading.getByText('example.com',{exact:true}).waitFor();
      const coffee=page.getByRole('article',{name:'Coffee price'});
      const inspect=coffee.getByRole('slider',{name:'Inspect point'});
      await inspect.press('End');
      assert.match(await coffee.locator('.visual-value').innerText(),/Tomorrow[\s\S]*400/);
      await coffee.locator('summary').getByText('Data',{exact:true}).click();
      const prices=coffee.getByRole('region',{name:'Chart data'});
      await prices.getByRole('button',{name:/Price/}).click();
      await prices.getByRole('cell',{name:'400',exact:true}).waitFor();
      await coffee.locator('summary').getByText('Data',{exact:true}).click();
      const priceAxes=coffee.locator('.chart-axes');
      await priceAxes.getByText('Axis settings',{exact:true}).click();
      await priceAxes.getByLabel('Scale').selectOption('log');
      await priceAxes.getByLabel('Minimum').fill('0');
      await priceAxes.getByRole('button',{name:'Apply',exact:true}).click();
      await priceAxes.getByRole('alert').getByText(/requires positive values/).waitFor();
      await priceAxes.getByLabel('Minimum').fill('10');
      await priceAxes.getByLabel('Maximum').fill('1000');
      await priceAxes.getByRole('button',{name:'Apply',exact:true}).click();
      await coffee.locator('img.visual-plot').waitFor();
      const capacity=page.getByRole('article',{name:'Capacity by region'});
      await capacity.locator('.recharts-bar-rectangle').first().waitFor();
      assert.equal(await capacity.locator('.recharts-bar-rectangle').count(),4);
      await capacity.getByRole('button',{name:'Baseline'}).click();
      assert.equal(await capacity.getByRole('button',{name:'Baseline'}).getAttribute('aria-pressed'),'false');
      assert.equal(await capacity.locator('.recharts-bar-rectangle').count(),2);
      await capacity.getByRole('button',{name:'Expand visual'}).click();
      const expandedChart=page.getByRole('dialog',{name:'Capacity by region'});
      await expandedChart.locator('.recharts-bar-rectangle').first().waitFor();
      assert.equal(await expandedChart.locator('.recharts-bar-rectangle').count(),2);
      await page.keyboard.press('Escape');
      const axes=capacity.locator('.chart-axes');
      await axes.getByText('Axis settings',{exact:true}).click();
      await axes.getByLabel('Minimum').fill('0');
      await axes.getByLabel('Maximum').fill('40');
      await axes.getByRole('button',{name:'Apply',exact:true}).click();
      await capacity.locator('img.visual-plot').waitFor();
      const scatter=page.getByRole('article',{name:'Load and latency'});
      await scatter.locator('.recharts-scatter-symbol').first().waitFor();
      assert.equal(await scatter.locator('.recharts-scatter-symbol').count(),4);
      const diagram=page.getByRole('article',{name:'Request flow'});
      await diagram.getByRole('button',{name:'Gateway',exact:true}).press('Enter');
      await diagram.getByText('Checks the session.').waitFor();
      await diagram.getByRole('list',{name:'Connections'}).getByRole('button',{name:'Service'}).press('Enter');
      const serviceNode=diagram.getByRole('region',{name:'Diagram canvas'}).getByRole('button',{name:'Service'});
      assert.equal(await serviceNode.getAttribute('aria-pressed'),'true');
      assert.equal(await serviceNode.evaluate(node=>document.activeElement===node),true);
      const wide=page.getByRole('article',{name:'Wide flow'});
      const wideCanvas=wide.getByRole('region',{name:'Diagram canvas'});
      await wideCanvas.locator('svg').waitFor();
      await wide.getByRole('button',{name:'Zoom in'}).click();
      await wide.getByRole('button',{name:'Fit diagram'}).click();
      assert.equal(await wideCanvas.evaluate(el=>el.scrollWidth <= el.clientWidth),true);
      assert.equal(await diagram.evaluate(el=>getComputedStyle(el).borderTopWidth),'0px');

      const candles=page.getByRole('article',{name:'Daily OHLC'});
      await candles.getByRole('slider',{name:'Inspect point'}).press('End');
      assert.match(await candles.locator('.visual-value').innerText(),/Tue[\s\S]*HIGH · 112[\s\S]*CLOSE · 102/);
      await wide.getByRole('button',{name:'Switch to horizontal layout'}).click();
      await wide.getByRole('button',{name:'Switch to vertical layout'}).click();
      await wideCanvas.locator('svg').waitFor();
      await page.waitForFunction(()=> {
        const svg=document.querySelector('[aria-labelledby] .diagram-canvas-content svg[aria-label="Wide flow"]');
        return svg && +svg.getAttribute('height') > +svg.getAttribute('width');
      });
      const scenario=page.getByRole('article',{name:'Cache scenarios'});
      await scenario.getByRole('slider',{name:'Cache size'}).press('End');
      await scenario.getByText('65%',{exact:true}).waitFor();
      const dashboard=page.getByRole('article',{name:'Orders dashboard'});
      const totals=dashboard.locator('.dashboard-metrics dd');
      assert.deepEqual(await totals.allTextContents(),['30','200ms']);
      await dashboard.getByLabel('Region',{exact:true}).selectOption({label:'North'});
      assert.deepEqual(await totals.allTextContents(),['10','150ms']);
      for (const [title,value] of [['Orders by week','7'],['Latency by region','150']]) {
        const chart=dashboard.getByRole('region',{name:title});
        await chart.getByText('Data',{exact:true}).click();
        await chart.getByRole('region',{name:'Chart data'}).getByRole('cell',{name:value,exact:true}).waitFor();
      }
      await dashboard.getByLabel('Region',{exact:true}).selectOption({label:'South'});
      await dashboard.getByLabel('Week',{exact:true}).selectOption({label:'W2'});
      await dashboard.getByText('No data matches these filters.').waitFor();
      assert.deepEqual(await totals.allTextContents(),['—','—']);
      await dashboard.getByRole('button',{name:'Reset filters'}).click();
      assert.deepEqual(await totals.allTextContents(),['30','200ms']);
      const toggleCoffee=page.locator('.finished-activity > button').filter({hasText:'Worked for 2s'});
      await toggleCoffee.getByText(/drew a chart/i).waitFor();
      const chartStep = page.locator('[data-turn-journal="coffee-trace"] .activity-timeline').getByText(/drew a chart/i);
      assert.equal(await chartStep.isVisible(),false);
      await toggleCoffee.click();
      await chartStep.waitFor();
      await toggleCoffee.click();
      const sources=page.locator('.turn-sources');
      await sources.getByRole('button',{name:'1 source'}).click();
      await sources.getByRole('link',{name:'example.com/docs'}).waitFor();
      await sources.getByRole('button',{name:'1 source'}).click();
      assert.equal(await page.getByRole('button',{name:'Side chat',exact:true}).count(),0);
      const project=page.getByRole('region',{name:'Code project example'});
      const projectToggle=project.getByRole('button',{name:'example',exact:true});
      await projectToggle.waitFor();
      await projectToggle.click();
      assert.equal(await projectToggle.getAttribute('aria-expanded'),'false');
      await projectToggle.click();
      assert.equal(await projectToggle.getAttribute('aria-expanded'),'true');
      await toggle('Project files');
      const filter=panel.getByRole('searchbox',{name:'Filter project files'});
      await filter.fill('readme');
      await panel.getByRole('button',{name:'src/README.md',exact:true}).waitFor();
      await filter.press('Escape');
      await page.getByRole('link',{name:'Read the project notes'}).click();
      const linkedReader=page.getByRole('complementary',{name:'File reader'});
      await linkedReader.getByRole('button',{name:'View source'}).waitFor();
      assert.equal(await panel.getByRole('button',{name:'README.md',exact:true}).getAttribute('aria-current'),'true');
      await linkedReader.getByRole('button',{name:'Close document'}).click();

      await page.evaluate(()=>{window.documentText='# Welcome\n\nFirst cited line\nSecond cited line';});
      await page.getByRole('link',{name:'Implementation notes',exact:true}).click();
      await linkedReader.getByRole('button',{name:'Read document',exact:true}).waitFor();
      assert.deepEqual(await linkedReader.locator('[data-cited-line]').allTextContents(),['First cited line','Second cited line']);
      await linkedReader.getByRole('button',{name:'Close document'}).click();
      await page.evaluate(()=>{delete window.documentText;});

      await panel.getByRole('button',{name:'Dockerfile.dev',exact:true}).click();
      await page.locator('.source-block .hljs-keyword').getByText('FROM',{exact:true}).waitFor();
      await panel.getByRole('button',{name:'main.ts',exact:true}).click();
      const reader=page.getByRole('complementary',{name:'File reader'});
      const sourceFile=panel.getByRole('button',{name:'main.ts',exact:true});
      assert.equal(await sourceFile.getAttribute('aria-current'),'true');
      await sourceFile.click({button:'right'});
      await page.getByRole('menuitem',{name:'Visual Studio Code'}).click();
      await reader.getByRole('button',{name:'Open in external editor'}).click();
      await page.getByRole('menuitem',{name:'TextEdit'}).click();
      const requests=await page.evaluate(()=>window.editorOpens);
      assert.deepEqual(requests.map(({project,workingPath,path,editor})=>[project,workingPath,path,editor]),[
        ['/tmp/example','/tmp/worktree','src/main.ts','vs_code'],
        ['/tmp/example','/tmp/worktree','src/main.ts','text_edit'],
      ]);
      const fileLabel=panel.getByText('very-long-source-file-name-that-should-stay-on-a-single-line.ts',{exact:true});
      assert.ok(await fileLabel.evaluate(el=>getComputedStyle(el).whiteSpace==='nowrap' && el.scrollWidth>el.clientWidth));
      await reader.locator('[data-slot=code-block] .hljs-number').getByText('42',{exact:true}).waitFor();
      assert.equal(await reader.locator('[data-numbered=true]').count(),1);
      assert.equal(await panel.locator('.project-tree').isVisible(),true);
      assert.ok((await reader.boundingBox()).x > (await panel.boundingBox()).x);
      await reader.getByRole('button',{name:'Comment on line 1'}).focus();
      await reader.getByRole('button',{name:'Comment on line 1'}).press('Enter');
      await reader.getByRole('textbox',{name:'Source line comment'}).fill('Check the return value');
      await reader.getByRole('button',{name:'Add comment'}).click();
      await reader.getByText('Check the return value').waitFor();
      await reader.getByRole('button',{name:'Send to agent'}).click();
      const composer=page.getByRole('form',{name:'Send a task'});
      await composer.getByRole('button',{name:'Stop',exact:true}).waitFor();
      const agentStatus=composer.getByRole('status',{name:'Agent status'});
      const livePhase=page.locator('[data-live-turn-phase]');
      await page.getByRole('button',{name:'Thinking…',exact:true}).waitFor();
      await livePhase.scrollIntoViewIfNeeded();
      await agentStatus.waitFor({state:'hidden'});
      await transcript.evaluate(el=>{ el.scrollTop=0; });
      await agentStatus.getByText('Thinking…',{exact:true}).waitFor();
      await livePhase.scrollIntoViewIfNeeded();
      await agentStatus.waitFor({state:'hidden'});
      assert.equal(await composer.getByRole('button',{name:'Send',exact:true}).count(),0);
      const review=await page.evaluate(()=>window.sentReview);
      assert.equal(review.sessionId,chatId);
      assert.match(review.prompt,/main\.ts:1[\s\S]*Check the return value/);
      const activity=page.locator('.finished-activity').last();
      assert.equal(await activity.locator(':scope > button').getAttribute('aria-expanded'),'false');
      assert.equal(await activity.locator('button:visible').count(),1);
      const liveLabel=activity.locator('.stage-live-label');
      assert.match(await liveLabel.innerText(),/Thinking|Considering|Working|Putting/);
      await livePhase.locator('.anna-thinking').waitFor();
      await activity.locator(':scope > button').press('Enter');
      await activity.locator('[data-phase=reasoning]').waitFor();
      await activity.locator(':scope > button').press('Enter');
      await page.evaluate(()=>window.traceEvent({type:'workspace_inspection',paths:null,incomplete:false}));
      await livePhase.getByText('Finding project documentation…',{exact:true}).waitFor();
      await livePhase.scrollIntoViewIfNeeded();
      await agentStatus.waitFor({state:'hidden'});
      await page.evaluate(()=>window.traceEvent({type:'workspace_inspection',paths:['docs/agents.MD', 'README.md'],sources:['README.md'],incomplete:false}));
      await page.evaluate(()=>window.traceEvent({type:'tool_started',id:'sketch',name:'show_diagram',input:'{}'}));
      await livePhase.getByText('Drawing a diagram…',{exact:true}).first().waitFor();
      assert.equal(await activity.locator('button:visible').count(),1);
      await page.evaluate(()=>window.traceEvent({type:'tool_finished',id:'sketch',name:'show_diagram',status:'succeeded',result:'{}'}));
      await page.evaluate(()=>{
        window.traceEvent({type:'tool_started',id:'visit',name:'mcp_call',input:'{}'});
        window.traceEvent({type:'browser_started',id:'visit'});
      });
      await livePhase.getByText('Using the browser…',{exact:true}).waitFor();
      assert.equal(await activity.locator('button:visible').count(),1);
      await page.evaluate(()=>window.traceEvent({type:'tool_finished',id:'visit',name:'mcp_call',status:'succeeded',result:'{}'}));
      await activity.locator(':scope > button').click();
      const reasoning=activity.locator('[data-phase=reasoning] [data-slot=trace-collapsible-trigger]:visible');
      assert.equal(await reasoning.evaluate(el=>getComputedStyle(el).backgroundColor),'rgba(0, 0, 0, 0)');
      await reasoning.click();
      assert.equal(await reasoning.getAttribute('aria-expanded'),'true');
      for (const width of await activity.locator('[data-slot=trace-collapsible-content-inner]:visible').evaluateAll(nodes=>nodes.map(el=>getComputedStyle(el).borderInlineStartWidth))) assert.equal(width,'0px');
      await page.evaluate(()=>window.traceEvent({type:'approval_requested',id:17,permission:{title:'Read document',details:'/tmp/example/readme.md'}}));
      const approval=page.getByRole('region',{name:'Activity'}).getByRole('group',{name:'Action approval'});
      await livePhase.getByText('Awaiting approval…',{exact:true}).waitFor();
      await approval.getByText('/tmp/example/readme.md',{exact:true}).waitFor();
      await approval.getByRole('button',{name:'Allow for session'}).click();
      assert.deepEqual(await page.evaluate(()=>window.approvalDecision),{sessionId:chatId,id:17,allow:true,forSession:true});
      await page.evaluate(()=>window.traceEvent({type:'approval_requested',id:19,permission:{
        title:'Call MCP tool issue_details',details:'connections:youtrack\nLocal process\n\n{"issueId":"QA-21"}'
      }}));
      await approval.getByText('connections:youtrack',{exact:true}).waitFor();
      assert.deepEqual(await approval.locator('dd').allTextContents(),['connections:youtrack','Local process','{"issueId":"QA-21"}']);
      await approval.getByRole('button',{name:'Deny'}).click();
      assert.deepEqual(await page.evaluate(()=>window.approvalDecision),{sessionId:chatId,id:19,allow:false,forSession:false});
      const commandArgs = JSON.stringify(['grep', '-n', 'path with spaces', 'docs/' + 'long-segment'.repeat(12)]);
      await page.evaluate(args=>window.traceEvent({type:'approval_requested',id:18,permission:{
        title:'Run project command',details:'Directory: /tmp/example\nExecutable: /opt/homebrew/bin/git\nArguments: '+args
      }}),commandArgs);
      await approval.getByText('Run project command',{exact:true}).waitFor();
      assert.deepEqual(await approval.locator('dt').allTextContents(),['Directory','Executable','Arguments']);
      assert.deepEqual(await approval.locator('dd').allTextContents(),['/tmp/example','/opt/homebrew/bin/git',commandArgs]);
      assert.equal(await approval.evaluate(el=>el.scrollWidth <= el.clientWidth),true);
      await approval.press('Escape');
      assert.deepEqual(await page.evaluate(()=>window.approvalDecision),{sessionId:chatId,id:18,allow:false,forSession:false});
      for (const [phase, label] of [['retrying','Retrying request…'], ['receiving','Receiving tokens…']]) {
        await page.evaluate(phase=>window.traceEvent({type:'model_phase', phase}),phase);
        await livePhase.getByText(label,{exact:true}).waitFor();
      }
      await page.evaluate(()=>window.traceEvent({type:'text',text:'Progress so far.\n\n'.repeat(35)}));
      await agentStatus.getByText('Writing response…',{exact:true}).waitFor();
      await page.evaluate(()=>window.traceEvent({type:'model_phase', phase:'receiving'}));
      await agentStatus.getByText('Receiving tokens…',{exact:true}).waitFor();
      const activeTurnInput=composer.getByRole('textbox',{name:'Task'});
      await activeTurnInput.fill('Follow up after the checks');
      await activeTurnInput.press('Enter');
      const activeTurnQueue=composer.getByRole('region',{name:'Queued messages'});
      await activeTurnQueue.getByText('Follow up after the checks',{exact:true}).waitFor();
      await page.evaluate(()=>window.traceEvent({type:'tool_started',id:'long-check',name:'run_check',input:'{}'}));
      await agentStatus.getByText('Running checks…',{exact:true}).waitFor();
      assert.equal(await agentStatus.evaluate(el=>el.getBoundingClientRect().bottom <= innerHeight),true);
      await activeTurnQueue.getByRole('button',{name:'Remove queued message'}).click();
      await page.evaluate(()=>{
        window.traceEvent({type:'tool_finished',id:'long-check',name:'run_check',status:'succeeded',result:'exit status: 0'});
        window.traceEvent({type:'context_compaction_started'});
      });
      await agentStatus.getByText('Compacting context…',{exact:true}).waitFor();
      await page.evaluate(()=>window.traceEvent({type:'context_compacted',messages:2,estimated_before:20,estimated_after:10,summary:'Fixture context'}));
      await agentStatus.getByText(/Thinking…|Continuing the task…/).waitFor();
      await page.evaluate(()=>window.finishReview());
      await composer.getByRole('button',{name:'Send',exact:true}).waitFor();
      assert.equal(await agentStatus.count(),0);
      const localProof=activity.locator('xpath=ancestor::div[@data-turn-journal][1]');
      const localSources=localProof.getByRole('button',{name:'1 source',exact:true});
      await localSources.click();
      await localProof.getByRole('link',{name:'README.md',exact:true}).waitFor();
      assert.equal(await localProof.getByRole('link',{name:'docs/agents.MD',exact:true}).count(),0);
      await localSources.click();
      await reader.getByRole('button',{name:'Edit',exact:true}).click();
      const edit=reader.getByRole('textbox',{name:'Edit source'});
      await edit.fill('const result = 43;\n');
      await edit.press('Control+s');
      await reader.getByText('43',{exact:true}).waitFor();
      const savedSource=await page.evaluate(()=>window.lastSave);
      assert.equal(savedSource.workingPath,'/tmp/worktree');
      assert.equal(savedSource.text,'const result = 43;\r\n');
      await reader.getByRole('button',{name:'Edit',exact:true}).click();
      await edit.fill('const result = 44;\n');
      await page.evaluate(()=>{window.codeText='const result = 99;\r\n';});
      await reader.getByRole('button',{name:'Save',exact:true}).click();
      await reader.getByRole('alert').getByText('File changed on disk. Your draft is still open.').waitFor();
      assert.equal(await edit.inputValue(),'const result = 44;\n');
      await reader.getByRole('button',{name:'Show disk version'}).click();
      await reader.getByText('99',{exact:true}).waitFor();
      await page.evaluate(()=>{window.codeText='const result = 101;\r\n';});
      await reader.getByRole('button',{name:'Check again'}).click();
      await reader.getByText('101',{exact:true}).waitFor();
      assert.equal(await edit.inputValue(),'const result = 44;\n');
      assert.ok(await reader.getByRole('button',{name:'Save',exact:true}).isDisabled());
      await reader.getByRole('button',{name:'Discard draft and open disk version'}).click();
      await reader.getByText('101',{exact:true}).waitFor();
      await toggle('Terminal');
      await panel.locator('.xterm-screen').waitFor();
      await panel.getByRole('button',{name:'README.md',exact:true}).click();
      await reader.getByRole('heading',{name:'Welcome'}).waitFor();
      await reader.getByRole('button',{name:'Edit',exact:true}).click();
      await reader.locator('[contenteditable=true]').fill('Edited document');
      await reader.getByRole('button',{name:'Save',exact:true}).click();
      assert.match(await page.evaluate(()=>window.documentText),/Edited document/);
      await panel.getByRole('button',{name:'report.md',exact:true}).click();
      await reader.getByRole('heading',{name:'Report'}).waitFor();
      await reader.getByRole('table').waitFor();
      assert.equal(await panel.locator('.terminal-pane').isVisible(),true);
      await panel.getByRole('button',{name:'data.json',exact:true}).click();
      await reader.getByText('price',{exact:false}).first().waitFor();
      assert.equal(await reader.locator('.project-json-viewer').evaluate(el=>getComputedStyle(el).borderTopWidth),'0px');
      const mainTask=page.getByRole('textbox',{name:'Task'});
      const thinking=page.locator('.finished-activity').first();
      await thinking.locator(':scope > button').click();
      assert.equal(await thinking.locator(':scope > button').getAttribute('aria-expanded'),'true');
      await thinking.locator(':scope > button').click();
      await page.locator('[data-message-id="r"]').getByRole('button',{name:'Ask in side chat'}).click();
      await page.locator('.side-chat-form .side-anchor').getByText('Inspection finished',{exact:false}).waitFor();
      await page.locator('[data-message-id="coffee-question"]').getByRole('button',{name:'Ask in side chat'}).click();
      const side=page.getByRole('region',{name:'Code side chat'});
      await side.getByRole('textbox',{name:'Side question'}).fill('What did we decide in the side pane?');
      await side.getByRole('button',{name:'Send side question'}).click();
      await side.getByText('Side answer for the worktree').waitFor();
      assert.equal(await page.evaluate(()=>window.sideRequests[0].sessionId),chatId);
      assert.match(await page.evaluate(()=>window.sideRequests[0].question),/Chart the price of coffee[\s\S]*What did we decide/);
      assert.equal(await mainTask.inputValue(),'');
      assert.equal(await page.locator('.activity-lane').getByText('Side answer for the worktree').count(),0);
      await side.getByRole('button',{name:'Close side chat'}).click();
      await panel.getByRole('button',{name:'report.html',exact:true}).click();
      const htmlFrame=page.frameLocator('iframe[title="Local HTML preview"]');
      const heading=htmlFrame.getByRole('heading',{name:'Worktree HTML'});
      await heading.waitFor();
      assert.equal(await heading.evaluate(el=>getComputedStyle(el).color),'rgb(10, 20, 30)');
      assert.equal(await htmlFrame.locator('a').getAttribute('href'),null);
      await panel.getByRole('button',{name:'report.pdf',exact:true}).click();
      const pdfPanel=reader.getByRole('region',{name:'Local PDF preview'});
      const pdfPage=pdfPanel.getByRole('img',{name:'PDF page 1'});
      await pdfPage.waitFor({timeout:15000});
      assert.ok(await pdfPage.evaluate(el=>el.getContext('2d').getImageData(el.width/2,el.height/2,1,1).data[2])>200);
      await pdfPanel.getByRole('button',{name:'Next PDF page'}).click();
      const next=pdfPanel.getByRole('img',{name:'PDF page 2'});
      await next.waitFor();
      assert.ok(await next.evaluate(el=>el.getContext('2d').getImageData(el.width/2,el.height/2,1,1).data[0])>170);
      assert.deepEqual(await page.evaluate(()=>window.previewReads.map(({project,workingPath,path})=>[project,workingPath,path])),[
        ['/tmp/example','/tmp/worktree','src/report.html'],
        ['/tmp/example','/tmp/worktree','src/style.css'],
        ['/tmp/example','/tmp/worktree','src/report.pdf'],
      ]);
      await reader.getByRole('button',{name:'Close document'}).click();
      await toggle('Git changes');

      assert.equal(await panel.locator('.project-git').isVisible(),true);
      assert.equal(await page.evaluate(()=>window.shellStarts),1);
      assert.equal(await panel.getByText('7 unchanged lines',{exact:true}).count(),2);
      await panel.getByRole('button',{name:'Comment on src/main.ts:9',exact:true}).click();
      await panel.getByRole('textbox',{name:'Line comment'}).press('Escape');
      assert.equal(await panel.locator('.split-diff-row .hljs-keyword').first().textContent(),'const');
      const divider=panel.getByRole('separator',{name:'Resize git and terminal'});
      const rect=await divider.boundingBox();
      const terminal=panel.locator('.terminal-pane');
      const initialHeight=(await terminal.boundingBox()).height;
      await page.waitForFunction(()=>window.shellRows>0);
      await page.waitForTimeout(100);
      const initialRows=await page.evaluate(()=>window.shellRows);
      await page.mouse.move(rect.x+12,rect.y+4);
      await page.mouse.down();
      await page.mouse.move(rect.x+12,rect.y-50,{steps:5});
      await page.mouse.up();
      assert.ok((await terminal.boundingBox()).height > initialHeight+35);
      await page.waitForFunction(rows=>window.shellRows>rows,initialRows);
      await divider.press('ArrowDown');
      assert.ok((await terminal.boundingBox()).height < initialHeight+45);
      const savedSize=await divider.getAttribute('aria-valuenow');
      await toggle('Git changes');
      await toggle('Git changes');
      assert.equal(await divider.getAttribute('aria-valuenow'),savedSize);
      await toggle('Browser');
      const browserGrip=page.getByRole('button',{name:'Move Browser'});
      await browserGrip.waitFor();
      const readFrame=()=>page.evaluate(()=>window.browserFrame);
      await page.waitForFunction(()=>window.browserFrame?.width>0);
      const oldFrame=await readFrame();
      const tree=page.locator('[data-dock-pane=files]');
      const treeBox=await tree.boundingBox();
      const browserBox=await browserGrip.boundingBox();
      await page.mouse.move(browserBox.x+24,browserBox.y+8);
      await page.mouse.down();
      await page.mouse.move(treeBox.x+18,treeBox.y+17,{steps:10});
      await page.mouse.up();
      await page.waitForFunction(height=>window.browserFrame?.height < height-50,oldFrame.height);
      await panel.getByRole('button',{name:'Move Terminal'}).press('ArrowRight');
      const columns=panel.getByRole('separator',{name:'Workspace columns'});
      const oldSplit=Number(await columns.getAttribute('aria-valuenow'));
      await columns.press('ArrowRight');
      assert.ok(Number(await columns.getAttribute('aria-valuenow'))>oldSplit);
      const terminalLayout=panel.getByRole('button',{name:'Terminal layout'});
      await terminalLayout.evaluate(button=>button.click());
      await page.getByRole('menuitem',{name:'Move to left column'}).waitFor();
      await page.keyboard.press('Escape');
      await terminalLayout.click();
      await page.getByRole('menuitem',{name:'Move to left column'}).click();
      await page.waitForFunction(()=>{
        const terminal=document.querySelector('[data-dock-pane="terminal"]');
        const tree=document.querySelector('[data-dock-pane="files"]');
        return terminal && tree && Math.abs(terminal.getBoundingClientRect().x-tree.getBoundingClientRect().x)<1;
      });
      await panel.getByRole('button',{name:'Move Terminal'}).press('ArrowRight');
      const stored=await page.evaluate(()=>localStorage.getItem('annacode/workspace-layout/v1'));
      assert.equal(await page.evaluate(()=>window.shellStarts),1);
      assert.equal(await page.evaluate(()=>document.documentElement.dataset.fontSize),'small');
      await page.reload();
      await panel.getByRole('button',{name:'Move Browser'}).waitFor();
      await panel.getByRole('button',{name:'Move Terminal'}).waitFor();
      assert.equal(await page.evaluate(()=>localStorage.getItem('annacode/workspace-layout/v1')),stored);
      const browserAfter=await panel.locator('[data-dock-pane=browser]').boundingBox();
      const terminalAfter=await terminal.boundingBox();
      assert.ok(browserAfter.x < terminalAfter.x);
      const compactText = await page.getByRole('textbox',{name:'Task'}).evaluate(el=>parseFloat(getComputedStyle(el).fontSize));
      await page.keyboard.press('Meta+,');
      const fontSize = page.getByRole('combobox',{name:'Text size'});
      await fontSize.click();
      await page.getByRole('option',{name:'Extra large',exact:true}).click();
      assert.equal(await page.evaluate(()=>document.documentElement.dataset.fontSize),'extra-large');
      await page.reload();
      assert.equal(await page.evaluate(()=>document.documentElement.dataset.fontSize),'extra-large');
      assert.ok(await page.getByRole('textbox',{name:'Task'}).evaluate(el=>parseFloat(getComputedStyle(el).fontSize)) > compactText);
      await panel.getByRole('button',{name:'Close browser panel'}).click();
      await toggle('Git changes');
      await toggle('Terminal');
      assert.equal(await page.evaluate(()=>window.shellCloses),1);
      const projectDirectory=panel.getByRole('button',{name:'src',exact:true});
      if (await projectDirectory.getAttribute('aria-expanded') === 'false') await projectDirectory.click();
      await panel.getByRole('button',{name:'README.md',exact:true}).click();
      await panel.getByRole('button',{name:'main.ts',exact:true}).click();
      const dockReader=panel.getByRole('complementary',{name:'File reader'});
      await dockReader.getByRole('button',{name:'Edit',exact:true}).click();
      await dockReader.getByRole('textbox',{name:'Edit source'}).fill('const result = 101;');
      const entry=await page.evaluate(()=>localStorage.getItem('annacode/workspace-layout/v1'));
      await panel.getByRole('button',{name:'Detach workspace'}).click();
      await page.getByRole('button',{name:'Return workspace'}).waitFor();
      const dock=await page.context().newPage();
      await dock.goto(origin+'/#workspace-dock');
      const detachedEditor=dock.getByRole('textbox',{name:'Edit source'});
      await detachedEditor.waitFor();
      assert.equal(await detachedEditor.inputValue(),'const result = 101;');
      await detachedEditor.fill('const result = 102;');
      assert.equal(await dock.evaluate(()=>localStorage.getItem('annacode/workspace-layout/v1')),entry);
      await dock.getByRole('separator',{name:'Workspace columns'}).press('ArrowLeft');
      const revised=await dock.evaluate(()=>localStorage.getItem('annacode/workspace-layout/v1'));
      assert.notEqual(revised,entry);
      const dockTreeFolder = dock.getByRole('button',{name:'src',exact:true});
      if (await dockTreeFolder.getAttribute('aria-expanded') === 'false') await dockTreeFolder.click();
      await dock.getByRole('button',{name:'main.ts',exact:true}).click();
      await dock.getByRole('button',{name:'Return to main window'}).click();
      await panel.getByRole('complementary',{name:'File reader'}).getByText('main.ts',{exact:true}).first().waitFor();
      assert.equal(await page.evaluate(()=>localStorage.getItem('annacode/workspace-layout/v1')),revised);
      assert.equal(await dockReader.getByRole('textbox',{name:'Edit source'}).inputValue(),'const result = 102;');
      assert.equal(await page.evaluate(()=>JSON.parse(localStorage.getItem('test/dock-session')).sessionId),chatId);
      await dock.close();
      await panel.getByRole('button',{name:'Close changes'}).click();
      const newChat=page.getByRole('button',{name:'New',exact:true});
      await newChat.click();
      await page.getByRole('navigation',{name:'Code navigation'}).waitFor();
      const projectsGroup=page.getByRole('region',{name:'Code projects'});
      const projectsToggle=projectsGroup.getByRole('button',{name:'Projects',exact:true});
      await projectsToggle.click();
      await project.waitFor({state:'hidden'});
      await projectsToggle.click();
      await project.waitFor();
      const codeHome=page.locator('.session[data-code-home]');
      await codeHome.getByRole('heading',{name:'What are we working on?'}).waitFor();
      const codeActivity=codeHome.getByRole('region',{name:'Code activity'});
      await codeActivity.getByRole('button',{name:'7d',exact:true}).click();
      await codeActivity.getByRole('grid',{name:'Code messages in the last 7 days'}).waitFor();
      await codeActivity.getByRole('button',{name:'Models',exact:true}).click();
      await codeActivity.locator('.code-activity-models, .code-activity-empty').waitFor();
      assert.equal(await codeActivity.getByRole('button',{name:'Models',exact:true}).getAttribute('aria-pressed'),'true');
      await codeHome.getByRole('button',{name:'Choose project',exact:true}).click();
      const projectPicker=page.getByRole('dialog',{name:'Add to a project'});
      await projectPicker.waitFor();
      await page.keyboard.press('Escape');
      await projectPicker.waitFor({state:'hidden'});
      const saved=async()=>{await page.evaluate(()=>window.dispatchEvent(new Event('pagehide')));return page.evaluate(()=>JSON.parse(localStorage.getItem('agent-harness/workbench/v1')));};
      assert.equal(await page.getByRole('button',{name:'Side chat',exact:true}).count(),0);
      const first=await saved();
      assert.notEqual(first.active,chatId);
      await newChat.click();
      assert.equal((await saved()).active,first.active);
      assert.equal((await saved()).chats.length,first.chats.length);
      await page.getByRole('textbox',{name:'Task'}).fill('Keep this draft');
      await newChat.click();
      const second=await saved();
      assert.notEqual(second.active,first.active);
      assert.equal(second.chats.find(c=>c.id===first.active).prompt,'Keep this draft');
      await page.reload();
      await newChat.click();
      assert.equal((await saved()).active,second.active);
      await page.getByRole('button',{name:'New session in example'}).click();
      await page.waitForFunction(()=>JSON.parse(localStorage.getItem('agent-harness/workbench/v1')).chats.filter(chat=>chat.folder==='/tmp/example').length===2);
      const projectChildren=await saved();
      assert.equal(projectChildren.chats.find(chat=>chat.id===projectChildren.active).folder,'/tmp/example');
      await page.getByRole('button',{name:'Manage project example'}).click();
      await page.getByRole('menuitem',{name:'Rename',exact:true}).click();
      const projectName = page.getByRole('textbox',{name:'Rename project'});
      await projectName.fill('Discarded name');
      await projectName.press('Escape');
      await page.getByRole('button',{name:'Manage project example'}).click();
      await page.getByRole('menuitem',{name:'Rename',exact:true}).click();
      await projectName.fill('Tools demo');
      await projectName.press('Enter');
      await page.getByRole('region',{name:'Code project Tools demo'}).waitFor();
      await page.getByRole('button',{name:'Permission mode: Manual'}).evaluate(button=>button.click());
      await page.getByRole('menuitemradio',{name:/Bypass permissions/}).click();
      const bypass=page.getByRole('dialog',{name:'Enable bypass permissions?'});
      await bypass.getByText('Edits and commands will run without approval.').waitFor();
      assert.equal(await bypass.getByText('/tmp/example',{exact:true}).count(),0);
      assert.ok(await bypass.evaluate(el => {
        const panel = el.getBoundingClientRect();
        const trigger = document.querySelector('.composer-permission').getBoundingClientRect();
        return panel.left >= 0 && panel.right <= innerWidth && Math.abs(panel.bottom - trigger.top) < 20;
      }));
      assert.equal(await bypass.getByRole('heading').evaluate(el => getComputedStyle(el).color),
        await bypass.getByRole('button',{name:'Enable bypass'}).evaluate(el => getComputedStyle(el).backgroundColor));
      assert.equal(await bypass.getByRole('button',{name:'Cancel'}).evaluate(el=>el===document.activeElement),true);
      await bypass.getByRole('button',{name:'Cancel'}).click();
      await page.getByRole('button',{name:'Permission mode: Manual'}).click();
      await page.getByRole('menuitemradio',{name:/Bypass permissions/}).click();
      await bypass.getByRole('button',{name:'Enable bypass'}).click();
      await page.getByRole('button',{name:'Permission mode: Bypass permissions'}).waitFor();
      const enabledBypass = page.getByRole('button',{name:'Permission mode: Bypass permissions'});
      assert.deepEqual(await enabledBypass.evaluate(el => {
        const { backgroundColor, boxShadow, borderTopColor } = getComputedStyle(el);
        return { backgroundColor, boxShadow, borderTopColor };
      }), { backgroundColor:'rgba(0, 0, 0, 0)',boxShadow:'none',borderTopColor:'rgba(0, 0, 0, 0)' });
      await saved();
      await page.reload();
      await page.getByRole('button',{name:'Permission mode: Bypass permissions'}).waitFor();
      await projectsGroup.getByRole('button',{name:'New project',exact:true}).click();
      await page.getByRole('dialog',{name:'New project'}).waitFor();
      await page.keyboard.press('Escape');
      await page.getByRole('button',{name:'Manage project Tools demo'}).click();
      await page.getByRole('menuitem',{name:'Archive'}).click();
      await page.getByRole('region',{name:'Code project Tools demo'}).waitFor({state:'hidden'});
      await openLibrary(page,'Projects');
      await page.getByRole('button',{name:'Show archived'}).click();
      await page.getByRole('button',{name:'Manage project Tools demo'}).click();
      await page.getByRole('menuitem',{name:'Restore'}).click();
      const group=page.getByRole('region',{name:'Code project Tools demo'});
      await group.getByRole('button',{name:'Manage project Tools demo'}).evaluate(button=>button.click());
      await page.getByRole('menuitem',{name:'Settings'}).click();
      await page.getByRole('dialog',{name:'Project settings'}).getByRole('button',{name:'Environment'}).click();
      await page.getByRole('button',{name:'Manage project files and folders'}).click();
      await page.getByRole('button',{name:'Add project context'}).click();
      await page.getByRole('menuitem',{name:'Link a folder…'}).click();
      await page.getByRole('button',{name:'Remove folder /tmp/linked'}).click();
      await page.getByRole('button',{name:'Remove folder /tmp/linked'}).waitFor({state:'hidden'});
      await projectsGroup.getByRole('button',{name:'New project',exact:true}).click();
      await page.getByRole('textbox',{name:'Name',exact:true}).fill('Code sandbox');
      await page.getByRole('textbox',{name:'What do you want to work on? (optional)'}).fill('Prepare release notes.');
      await page.getByLabel('Reference files (optional)').setInputFiles({
        name:'release-brief.txt',mimeType:'text/plain',buffer:Buffer.from('Release checklist'),
      });

      await page.getByRole('button',{name:'Choose folder…',exact:true}).click();
      assert.equal(await page.evaluate(()=>window.fixtureProjectRequest?.chooseLocation),true);
      const created=page.getByRole('region',{name:'Code project Code sandbox'});
      await created.waitFor();
      await page.getByRole('textbox',{name:'Task'}).waitFor();
      const projectWorkspace=page.getByRole('main',{name:'Code project Code sandbox'});
      await projectWorkspace.getByText(/^No threads yet/).waitFor();
      assert.equal(await projectWorkspace.getByRole('button',{name:'Scheduled',exact:true}).count(),0);
      assert.equal(await projectWorkspace.locator('.project-date time').count(),1);
      await page.setViewportSize({width:740,height:650});
      const leftDivider = page.getByRole('separator',{name:'Sidebar width',exact:true});
      const leftHandle = await leftDivider.boundingBox();
      await page.mouse.move(leftHandle.x + 3,leftHandle.y + leftHandle.height / 2);
      await page.mouse.down();
      await page.mouse.move(168,leftHandle.y + leftHandle.height / 2,{steps:5});
      await page.mouse.up();
      const narrowGeometry = await page.evaluate(() => {
        const right = selector => document.querySelector(selector).getBoundingClientRect().right;
        return { rail: right('.sidebar'), modes: right('.workspace-modes'), search: right('.sidebar-search'), account: right('.sidebar-account-trigger') };
      });
      assert.ok(narrowGeometry.modes <= narrowGeometry.rail + 1);
      assert.ok(narrowGeometry.search <= narrowGeometry.rail + 1);
      assert.ok(narrowGeometry.account <= narrowGeometry.rail + 1);
      assert.ok((await projectWorkspace.locator('.project-hub-heading').boundingBox()).height < 72);
      await projectWorkspace.getByRole('button',{name:'Project settings'}).locator('svg').waitFor({state:'visible'});
      await leftDivider.press('ArrowRight');
      await leftDivider.press('ArrowRight');
      await leftDivider.press('ArrowRight');
      await page.setViewportSize({width:1200,height:850});
      const projectDivider = projectWorkspace.getByRole('separator',{name:'Resize project sidebar'});
      const widthBefore = (await projectWorkspace.getByRole('complementary',{name:'Project sidebar'}).boundingBox()).width;
      await projectDivider.press('ArrowLeft');
      assert.ok((await projectWorkspace.getByRole('complementary',{name:'Project sidebar'}).boundingBox()).width > widthBefore);
      const dividerBounds = await projectDivider.boundingBox();
      const dividerX = dividerBounds.x + dividerBounds.width / 2;
      const dividerY = dividerBounds.y + dividerBounds.height / 2;
      await page.mouse.move(dividerX,dividerY);
      await page.mouse.down();
      await page.mouse.move(dividerX + 24,dividerY,{steps:4});
      await page.mouse.up();
      assert.ok(Number(await projectDivider.getAttribute('aria-valuenow')) < 46);
      const toggleLeft = page.getByRole('button',{name:'Hide sidebar',exact:true});
      await toggleLeft.click();
      const bounds = await projectWorkspace.boundingBox();
      assert.ok(bounds.x >= 0 && bounds.width <= 1200);
      await page.getByRole('button',{name:'Show sidebar',exact:true}).click();
      const schedulePrompt = 'Every Monday at 8 AM, prepare the weekly release digest';
      const projectComposer = projectWorkspace.getByRole('textbox',{name:'Task'});
      await projectComposer.fill(schedulePrompt);
      await projectWorkspace.getByRole('button',{name:'Send',exact:true}).click();
      await projectWorkspace.getByText(/^Task scheduled/).waitFor();
      const scheduledToggle = projectWorkspace.getByRole('switch',{name:'prepare the weekly release digest'});
      await scheduledToggle.click();
      assert.equal(await scheduledToggle.getAttribute('aria-checked'),'false');
      await projectWorkspace.getByText(/· Paused/).waitFor();
      await projectComposer.fill(schedulePrompt);
      await projectWorkspace.getByRole('button',{name:'Send',exact:true}).click();
      await projectWorkspace.getByText('This task already exists and is paused.').waitFor();
      assert.equal(await scheduledToggle.count(),1);
      await scheduledToggle.click();
      assert.equal(await scheduledToggle.getAttribute('aria-checked'),'true');
      const schedule = await page.evaluate(() => JSON.parse(localStorage.getItem('annacode-project-schedules'))[0]);
      const wakeupToggle=projectWorkspace.getByRole('checkbox',{name:'Open AnnaCode in the background when a task is due'});
      if (await wakeupToggle.count()) {
        await wakeupToggle.check();
        await page.waitForFunction(() => window.fixtureWakeups?.length === 1);
        assert.deepEqual(await page.evaluate(() => window.fixtureWakeups),[{day:1,hour:8,minute:0}]);
        await wakeupToggle.uncheck();
        await page.waitForFunction(() => window.fixtureWakeups?.length === 0);
      }
      try {
        await page.evaluate(next => {
          window.fixtureRealNow = Date.now;
          Date.now = () => next + 1;
        },schedule.next);
        await projectWorkspace.getByText('Weekly release digest ready.').waitFor();
      } finally {
        await page.evaluate(() => { Date.now = window.fixtureRealNow; });
      }
      const scheduledRequest = await page.evaluate(() => window.scheduledRequest);
      assert.equal(scheduledRequest.sessionId,schedule.chatId);
      assert.equal(scheduledRequest.request.bypass_permissions,false);
      assert.equal(scheduledRequest.request.background,true);
      await page.waitForFunction(previous => {
        const updated=JSON.parse(localStorage.getItem('annacode-project-schedules'))[0];
        return updated.next > previous && updated.dispatch === undefined;
      },schedule.next);
      await scheduledToggle.click();
      await projectWorkspace.getByRole('button',{name:'Project menu'}).click();
      await page.getByRole('menuitem',{name:/Usage.*42 output tokens/}).click();
      const projectSettings = page.getByRole('dialog',{name:'Project settings'});
      await projectSettings.getByRole('heading',{name:'Project usage'}).waitFor();
      assert.equal(await projectSettings.getByRole('row').count(),2);
      const settingsHeight = await projectSettings.evaluate(el => el.offsetHeight);
      for (const section of ['General','Memory','Environment','Usage','Skills & plugins']) {
        await projectSettings.getByRole('button',{name:section,exact:true}).click();
        assert.equal(await projectSettings.evaluate(el => el.offsetHeight),settingsHeight);
      }

      await projectSettings.getByText('Docs fixture').waitFor();
      await projectSettings.getByRole('button',{name:'Close dialog'}).click();
      await projectSettings.waitFor({state:'hidden'});

      await projectWorkspace.getByRole('button',{name:'Context',exact:true}).click();
      await projectWorkspace.getByText('Prepare release notes.',{exact:true}).waitFor();
      await projectWorkspace.getByRole('button',{name:'Pin release-brief.txt'}).click();
      await projectWorkspace.getByRole('button',{name:'Unpin release-brief.txt'}).waitFor();

      await projectWorkspace.getByRole('button',{name:'Add project context'}).click();
      await page.getByRole('menuitem',{name:'Link a folder…'}).click();
      await projectWorkspace.getByRole('button',{name:'Remove folder /tmp/linked'}).waitFor();
      await projectWorkspace.getByRole('button',{name:'Usage',exact:true}).click();
      await projectSettings.getByRole('heading',{name:'Project usage'}).waitFor();
      await projectSettings.getByRole('button',{name:'Close dialog'}).click();
      await projectSettings.waitFor({state:'hidden'});
      await projectWorkspace.getByRole('button',{name:'Add project context'}).click();
      await page.getByRole('menuitem',{name:'Add a GitHub file…'}).click();
      const githubImport=page.getByRole('dialog',{name:'Import from GitHub'});
      await githubImport.getByLabel('File link').fill('https://github.com/example/example/blob/main/imported.md');
      await githubImport.getByRole('button',{name:'Import file'}).click();
      await projectWorkspace.getByRole('button',{name:'Pin imported.md'}).waitFor();
      await projectWorkspace.getByRole('button',{name:'Add project context'}).click();
      await page.getByRole('menuitem',{name:'Add a Google Drive file…'}).click();
      const driveImport=page.getByRole('dialog',{name:'Import from Google Drive'});
      await driveImport.getByLabel('File link').fill('https://drive.google.com/file/d/example/view');
      await driveImport.getByLabel('Reference filename').fill('drive-notes.txt');
      await driveImport.getByRole('button',{name:'Import file'}).click();
      await projectWorkspace.getByRole('button',{name:'Pin drive-notes.txt'}).waitFor();
      await page.evaluate(() => { window.fixtureArtifacts = {files:[{project:'/tmp/artifacts',path:'saved-brief.md'}],errors:[]}; });
      await projectWorkspace.getByRole('button',{name:'Add project context'}).click();
      await page.getByRole('menuitem',{name:'Add an artifact…'}).click();
      await page.getByRole('dialog',{name:'Add an artifact'}).getByRole('button',{name:/saved-brief.md/}).click();
      await projectWorkspace.getByRole('button',{name:'Pin saved-brief.md'}).waitFor();
      await page.evaluate(() => { delete window.fixtureArtifacts; });
      await projectComposer.fill('Write the announcement and draft a separate FAQ');
      await projectWorkspace.getByRole('button',{name:'Send',exact:true}).click();
      await projectWorkspace.getByText(/^Started 2 of 2 threads/).waitFor();
      await page.waitForFunction(() => window.fixtureThreadRuns?.length === 2);
      assert.equal(new Set(await page.evaluate(() => window.fixtureThreadRuns)).size,2);

      await projectWorkspace.getByRole('button',{name:'Threads',exact:true}).click();
      await projectWorkspace.getByRole('region',{name:'Project thread artifacts'}).getByText('thread-result.md',{exact:true}).first().waitFor();
      await projectWorkspace.getByRole('button',{name:'New project thread'}).click();
      await projectWorkspace.getByRole('button',{name:'Open thread in workspace'}).waitFor();
      assert.equal(await projectWorkspace.getByRole('textbox',{name:'Task'}).count(),2);
      await projectWorkspace.getByRole('button',{name:'Threads',exact:true}).first().click();
      await projectWorkspace.getByRole('button',{name:'Thread options'}).click();
      await projectWorkspace.getByRole('button',{name:'Create threads from a list'}).click();
      await projectWorkspace.getByLabel('One task per line, up to six').fill('Review the changelog\nWrite release notes');
      await projectWorkspace.getByRole('button',{name:'Create thread drafts'}).click();
      const threadList = projectWorkspace.getByRole('region',{name:'Project threads'});
      await threadList.getByRole('button',{name:'Review the changelog',exact:true}).click();
      await projectWorkspace.getByRole('textbox',{name:'Task'}).last().waitFor();
      assert.equal(await projectWorkspace.getByRole('textbox',{name:'Task'}).last().inputValue(),'Review the changelog');

      await projectWorkspace.getByRole('button',{name:'All projects'}).click();
      await page.getByRole('group',{name:'Workspace mode'}).getByRole('button',{name:/^Chat mode/}).click();
      await openLibrary(page,'Projects');
      await page.locator('.project-link').filter({hasText:'Code sandbox'}).click();
      await page.getByRole('group',{name:'Workspace mode'}).getByRole('button',{name:'Code mode',exact:true}).waitFor();
      await projectWorkspace.waitFor();
      const activeProject=await saved();
      assert.equal(activeProject.chats.find(c=>c.id===activeProject.active).folder,'/tmp/Code sandbox');
      await created.getByRole('button',{name:'Manage project Code sandbox'}).click();
      await page.getByRole('menuitem',{name:'Delete'}).click();
      await page.getByRole('dialog').getByRole('button',{name:'Delete project'}).click();
      await created.waitFor({state:'hidden'});
      await projectWorkspace.waitFor({state:'hidden'});
      assert.ok((await saved()).chats.some(c=>c.id===activeProject.active));
      await page.locator('#workspace-sidebar').getByRole('button',{name:'Plugins',exact:true}).click();
      await page.getByRole('button',{name:'Connectors',exact:true}).click();
      const directory=page.getByRole('region',{name:'MCP servers'});
      await page.locator('.installed-list .plugin-summary').filter({hasText:'Docs fixture'}).click();
      await directory.getByRole('button',{name:'Connect and inspect tools'}).click();
      await directory.getByText('approximately 78 schema tokens',{exact:false}).waitFor();
      const access=directory.getByRole('switch',{name:'Allow tool lookup'});
      await access.click();
      assert.deepEqual(await page.evaluate(()=>JSON.parse(localStorage.getItem('fixture/disabled'))),['lookup']);
      await page.evaluate(()=>{
        const state=JSON.parse(localStorage.getItem('agent-harness/workbench/v1'));
        sessionStorage.setItem('fixture/questions',JSON.stringify({[state.active]:{
          id:'decision-fixture',prompt:'Which test environment should we use?',recommendation:0,options:[
            {label:'Separate worktree',detail:'Create an isolated checkout with its own test results.'},
            {label:'Shared test server',detail:'The team must authorize access before tests start.'},
            {label:'Plan only',detail:'Record next steps without running tests.'}],
        }}));
      });
      await page.reload();
      const decision=page.getByRole('region',{name:'Which test environment should we use?'});
      const firstChoice=decision.getByRole('button',{name:'Separate worktree',exact:true});
      await firstChoice.waitFor();
      if(process.env.AGENT_CAPTURE) await decision.screenshot({path:'/tmp/anna19-decision-'+engine+'.png'});
      await decision.getByText('Recommended',{exact:true}).waitFor();
      assert.equal(await firstChoice.getAttribute('aria-pressed'),'true');
      assert.equal(await decision.getByRole('button',{name:'Skip'}).count(),0);
      await firstChoice.press('ArrowDown');
      assert.equal(await decision.getByRole('button',{name:'Shared test server'}).evaluate(el=>el===document.activeElement),true);
      const custom=decision.getByRole('textbox',{name:'Something else'});
      await custom.fill('123');
      await custom.press('Escape');
      await firstChoice.waitFor({state:'hidden'});
      await page.getByRole('textbox',{name:'Task'}).waitFor();
      await decision.getByRole('button',{name:'Show options'}).click();
      assert.equal(await custom.inputValue(),'123');
      await custom.fill('');
      assert.equal(await page.evaluate(()=>window.sentDecision),undefined);
      await firstChoice.press('3');
      assert.equal(await page.evaluate(()=>window.sentDecision),undefined);
      await decision.getByRole('button',{name:'Send',exact:true}).waitFor();
      assert.equal(await decision.getByRole('button',{name:'Send',exact:true}).getAttribute('title'),'⌘ Return');
      await decision.getByRole('button',{name:'Plan only',exact:true}).click();
      await page.keyboard.press('Meta+Enter');
      await page.getByText('Choice received.').waitFor();
      await decision.waitFor({state:'hidden'});
      await page.evaluate(()=>window.finishDecision());
      assert.equal(await page.evaluate(()=>window.sentDecision.prompt),'3. Plan only');
      const previousQuestion = page.getByLabel('Previous agent question');
      await previousQuestion.waitFor();
      assert.equal(await previousQuestion.getAttribute('open'),null);
      await page.evaluate(()=>{
        const state=JSON.parse(localStorage.getItem('agent-harness/workbench/v1'));
        const options=[{label:'First',detail:'First option'},{label:'Second',detail:'Second option'}];
        sessionStorage.setItem('fixture/questions',JSON.stringify({[state.active]:{
          id:'decision-fixture',prompt:'Which format?',recommendation:0,options,
          followups:[{prompt:'Which language?',recommendation:0,options}]
        }}));
      });
      await page.reload();
      const batch=page.locator('.composer-decision');
      await batch.getByRole('textbox').fill('Unfinished');
      await batch.getByRole('button',{name:'Next question'}).click();
      await batch.getByRole('button',{name:'Second',exact:true}).click();
      await batch.press('Control+Enter');
      await batch.getByText('1 of 2').waitFor();
      assert.equal(await page.evaluate(()=>window.sentDecision),undefined);
      assert.equal(await batch.getByRole('textbox').inputValue(),'Unfinished');
      await batch.getByRole('textbox').fill('Markdown');
      await batch.getByRole('textbox').press('Enter');
      await page.getByText('Choice received.').last().waitFor();
      await page.waitForFunction(()=>window.sentDecision);
      assert.equal(await page.evaluate(()=>window.sentDecision.prompt),'1. Markdown\n2. Second');
      await page.evaluate(()=>window.finishDecision());
      await batch.waitFor({state:'hidden'});
      await page.evaluate(()=>{
        const state=JSON.parse(localStorage.getItem('agent-harness/workbench/v1'));
        sessionStorage.setItem('fixture/questions',JSON.stringify({[state.active]:{
          id:'decision-fixture',prompt:'Keep the draft?',recommendation:1,can_skip:true,
          options:[{label:'Discard',detail:'Remove the draft.'},{label:'Keep',detail:'The draft is saved locally.'}]
        }}));
      });
      await page.reload();
      const offer=page.locator('.composer-decision[data-proposal]');
      await offer.getByText('The draft is saved locally.').waitFor();
      await offer.getByLabel('Reply later').click();
      assert.equal(await page.evaluate(()=>window.sentDecision),undefined);
      await offer.getByLabel('Show options').click();
      await offer.press('Meta+Enter');
      await page.waitForFunction(()=>window.sentDecision);
      assert.equal(await page.evaluate(()=>window.sentDecision.prompt),'2. Keep');
      await page.evaluate(()=>window.finishDecision());
      await offer.waitFor({state:'hidden'});
      await page.addInitScript(() => {
        if (window !== window.top || sessionStorage.getItem('sidebar-fixture-ready')) return;
        sessionStorage.setItem('sidebar-fixture-ready', 'true');
        const key = 'agent-harness/workbench/v1';
        const state = JSON.parse(localStorage.getItem(key));
        const active = 'b'.repeat(32);
        const item = (id, title, ago, pinned = false) => ({
          id, title, pinned, mode:'chat', greeting:0, folder:null, prompt:'', preset:'custom',
          connection:{baseUrl:'http://127.0.0.1:11478/v1',model:'fixture-model'},
          updatedAt:Date.now() - ago, entries:[{id:'sample-'+id,kind:'user',text:'Sidebar fixture'}],
        });
        state.active = active;
        state.chats.push(item(active,'Recent chat',0), item('c'.repeat(32),'Earlier chat',360000000),
          item('d'.repeat(32),'Pinned chat',360000000,true));
        localStorage.setItem(key,JSON.stringify(state));
      });
      await page.reload();
      const sidebar=page.getByRole('complementary',{name:'Workspace sidebar'});
      const nav=sidebar.getByRole('navigation',{name:'Chat navigation'});
      await nav.getByRole('button',{name:'New chat'}).waitFor();
      assert.deepEqual(await nav.getByRole('button').evaluateAll(nodes=>nodes.map(node=>node.getAttribute('aria-label') ?? node.textContent.trim().replace(/⌘K$/, ''))),
        ['New chat','Create']);
      const shortcuts=sidebar.getByRole('navigation',{name:'Chat shortcuts'});
      const recentChat=sidebar.getByRole('button',{name:'Recent chat',exact:true});
      await recentChat.waitFor();
      assert.equal(await recentChat.getAttribute('aria-current'),'page');
      assert.equal(await sidebar.locator('.conversation-date').count(),0);
      const filterChats=sidebar.getByRole('button',{name:'Filter chats'});
      await filterChats.click();
      await page.getByRole('menuitemradio',{name:'Date',exact:true}).click();
      assert.equal(await sidebar.locator('.conversation-date').count(),2);
      await page.reload();
      await recentChat.waitFor();
      assert.equal(await sidebar.locator('.conversation-date').count(),2);
      await filterChats.click();
      await page.getByRole('menuitem',{name:'Search titles or projects'}).click();
      await sidebar.getByRole('searchbox',{name:'Search chats'}).fill('earlier');
      await sidebar.getByRole('button',{name:'Earlier chat',exact:true}).waitFor();
      assert.equal(await recentChat.count(),0);
      await sidebar.getByRole('searchbox',{name:'Search chats'}).press('Escape');
      await recentChat.waitFor();
      assert.equal(await sidebar.getByRole('button',{name:/Dispatch/}).count(),0);
      await shortcuts.getByRole('button',{name:'Search',exact:true}).click();
      const searchDialog=page.getByRole('dialog',{name:'Search workspace'});
      const query=searchDialog.getByRole('combobox');
      await query.waitFor();
      assert.equal(await query.evaluate(node=>node===document.activeElement),true);
      const beforeFilter = await searchDialog.evaluate(node => node.offsetHeight);
      await query.press('Alt+ArrowRight');
      assert.equal(await searchDialog.evaluate(node => node.offsetHeight), beforeFilter);
      assert.equal(await searchDialog.getByRole('button',{name:'Artifacts',exact:true}).getAttribute('aria-pressed'),'true');
      await query.press('Escape');
      await searchDialog.waitFor({state:'hidden'});

      const dictationInput = page.getByRole('textbox',{name:'Task'});
      await dictationInput.fill('Draft text');
      await page.getByRole('button',{name:'Voice dictation'}).click();
      await page.getByRole('button',{name:'Stop dictation'}).waitFor();
      assert.equal(await dictationInput.inputValue(), 'Draft text Live dictated words');
      assert.ok(await page.evaluate(() => window.fixtureVoiceDownloaded));
      assert.equal(await page.locator('[data-dictated-word]').evaluateAll(words => words.flatMap(word => word.getAnimations()).length), 0);
      await page.getByRole('button',{name:'Discard dictation'}).click();
      assert.equal(await dictationInput.inputValue(), 'Draft text');
      await dictationInput.fill('');

      await dictationInput.fill('Verify the pause flow');
      await dictationInput.press('Enter');
      const commentReceipt = page.getByRole('link',{name:'Open comment in QA-73',exact:true});
      await commentReceipt.waitFor();
      const commentPermalink = 'https://tracker.example/issue/QA-73#focus=Comments-7-123.0-0';
      assert.equal(await commentReceipt.getAttribute('href'),commentPermalink);
      await commentReceipt.click();
      assert.equal(await page.evaluate(()=>window.openedMessageLink),commentPermalink);
      await page.getByRole('button',{name:'Stop',exact:true}).waitFor();
      await page.evaluate(()=>window.finishExternalAction());
      await page.getByText('Saved the evidence before pausing.',{exact:true}).waitFor();
      const continueTurn=page.getByRole('button',{name:'Continue from here',exact:true});
      await continueTurn.waitFor();
      await page.waitForFunction(() => {
        const state = JSON.parse(localStorage.getItem('agent-harness/workbench/v1'));
        const trace = state.chats.find(chat => chat.id === state.active)?.entries.findLast(entry => entry.kind === 'trace');
        return trace?.outcome === 'paused' && trace.steps.length === 0 && Object.keys(state.traceStorage).some(key => key.endsWith('/' + trace.id));
      });
      await page.reload();
      await commentReceipt.waitFor();
      const savedSteps = await page.evaluate(async () => {
        const state = JSON.parse(localStorage.getItem('agent-harness/workbench/v1'));
        const trace = state.chats.find(chat => chat.id === state.active).entries.findLast(entry => entry.kind === 'trace');
        const reference = state.traceStorage[state.active + '/' + trace.id];
        const database = await new Promise((resolve, reject) => {
          const request = indexedDB.open('agent-harness-activity', 1);
          request.onsuccess = () => resolve(request.result);
          request.onerror = () => reject(request.error);
        });
        try {
          return await new Promise((resolve, reject) => {
            const request = database.transaction('traces').objectStore('traces').get(reference);
            request.onsuccess = () => resolve(request.result);
            request.onerror = () => reject(request.error);
          });
        } finally {
          database.close();
        }
      });
      assert.ok(savedSteps.some(step => step.kind === 'tool' && step.result === 'Saved evidence fixture'));
      const pausedActions = page.locator('.turn-resume-actions').last();
      const pausedJournalLink = pausedActions.getByRole('link',{name:'Show steps'});
      const pausedJournalId = (await pausedJournalLink.getAttribute('href')).slice(1);
      await pausedJournalLink.click();
      const pausedJournal = page.locator(`[id=${JSON.stringify(pausedJournalId)}]`);
      await pausedJournal.getByRole('button',{name:/Read files/}).first().waitFor();
      await page.evaluate(() => {
        const key = 'agent-harness/workbench/v1';
        const state = JSON.parse(localStorage.getItem(key));
        const chat = state.chats.find(chat => chat.id === state.active);
        chat.mode = 'code';
        chat.entries.findLast(entry => entry.kind === 'trace').outcome = 'running';
        sessionStorage.setItem('fixture/workbench-restore', JSON.stringify(state));
      });
      await page.reload();
      await page.locator('.turn-resume-actions').getByText(/Last successful step/).last().waitFor();
      await page.evaluate(() => {
        const state = JSON.parse(localStorage.getItem('agent-harness/workbench/v1'));
        const trace = state.chats.find(chat=>chat.id===state.active).entries.findLast(entry=>entry.kind==='trace');
        trace.outcome='running';
        trace.steps=[{kind:'tool',id:'go',callId:'go',at:10,name:'run_check',input:'{}',status:'succeeded',
          result:'--- PASS: TestOther (0.01s)\n--- SKIP: TestService (0.00s)\nok probe'}];
        sessionStorage.setItem('fixture/workbench-restore',JSON.stringify(state));
      });
      await page.reload();
      await page.locator('.turn-resume-actions').getByText('TestService').waitFor();
      await continueTurn.click();
      await page.getByText('Resumed from the saved evidence.',{exact:true}).waitFor();
      await continueTurn.waitFor({state:'hidden'});

      await dictationInput.fill('Проверь бюджет');
      await page.getByRole('button',{name:'Composer actions'}).click();
      await page.getByRole('menuitem',{name:'Pause agent work…'}).click();
      const requestLimit = page.getByLabel('Model requests',{exact:false});
      assert.equal(await requestLimit.count(),0);
      await page.getByRole('button',{name:'Custom conditions'}).click();
      await requestLimit.fill('97');
      assert.ok(await page.getByRole('button',{name:'Apply'}).isEnabled());
      await requestLimit.fill('0');
      assert.ok(await page.getByRole('button',{name:'Apply'}).isDisabled());
      await requestLimit.fill('1');
      await page.getByRole('button',{name:'Apply'}).click();
      await page.getByRole('button',{name:'Custom conditions'}).click();
      await page.getByRole('button',{name:'Pause after 10 min'}).click();
      await dictationInput.press('Enter');
      const budgetUpdate = 'Отчёт собран. Сверяю его с критериями.';
      const progressLine = page.locator('.stage-live-label').filter({hasText:budgetUpdate,visible:true});
      await page.locator('[data-live-turn-phase]').scrollIntoViewIfNeeded();
      await page.locator('.composer-agent-status').waitFor({state:'hidden'});
      await progressLine.waitFor();
      assert.equal(await progressLine.count(),1);
      await page.evaluate(()=>window.finishBudgetFixture());
      const budgetPause = page.getByRole('region',{name:'Работа на паузе'});
      await budgetPause.getByText(/Сверить отчёт с критериями/).waitFor();
      assert.equal(await page.getByText('Бюджет исчерпан (служебная запись).',{exact:true}).count(),0);
      await page.getByText('Подтверждено · отчёт собран',{exact:true}).waitFor();
      await page.getByText('Осталось проверить · итоговые значения',{exact:true}).waitFor();
      await budgetPause.getByRole('button',{name:'Детали',exact:true}).click();
      await page.locator('.thought-trace[data-phase=actions] button').last().click();
      await page.locator('.trace-event').getByText(budgetUpdate,{exact:true}).waitFor();
      await budgetPause.getByRole('button',{name:'Продолжить ещё 10 мин'}).click();
      await page.getByText('Проверка отчёта завершена.',{exact:true}).waitFor();
      await budgetPause.waitFor({state:'hidden'});
      assert.deepEqual(await page.evaluate(()=>window.budgetRequests),[
        '/budget 600s\nПроверь бюджет',
        '/budget 600s\nПродолжи актуальное поручение с первого незавершённого шага.',
      ]);

      // A second WebView shares the persisted workbench. Wait for the debounced
      // save of the completed turn before opening it with an empty composer.
      await page.waitForFunction(() => {
        const saved = JSON.parse(localStorage.getItem('agent-harness/workbench/v1'));
        const current = saved.chats.find(chat => chat.id === saved.active);
        return !current?.prompt && current?.entries.some(entry => entry.text === 'Проверка отчёта завершена.');
      });
      const motionPage = await context.newPage();
      await motionPage.emulateMedia({reducedMotion:'no-preference'});
      await motionPage.goto(origin);
      const animatedInput = motionPage.getByRole('textbox',{name:'Task'});
      await animatedInput.waitFor();
      await motionPage.evaluate(() => {
        const animate = Element.prototype.animate;
        const stroke = CanvasRenderingContext2D.prototype.stroke;
        window.dictationMotion = {words:[], pixels:0};
        Element.prototype.animate = function(frames, options) {
          if (this.hasAttribute('data-dictated-word')) window.dictationMotion.words.push([this.textContent, options.delay]);
          return animate.call(this, frames, options);
        };
        CanvasRenderingContext2D.prototype.stroke = function(...args) {
          if (this.canvas.matches('[aria-hidden=true]')) window.dictationMotion.pixels++;
          return stroke.apply(this, args);
        };
      });
      await motionPage.getByRole('button',{name:'Voice dictation'}).click();
      await motionPage.waitForFunction(() => window.dictationMotion.pixels > 0);
      assert.deepEqual(await motionPage.evaluate(() => window.dictationMotion.words), [['Live',0],['dictated',28],['words',56]]);
      await motionPage.evaluate(() => {
        window.firstDictatedWord = document.querySelector('[data-dictated-word]');
        window.extendFixtureVoice('Live dictated words continue here');
      });
      await motionPage.waitForFunction(() => window.dictationMotion.words.length === 5);
      assert.equal(await animatedInput.inputValue(), 'Live dictated words continue here');
      assert.ok(await motionPage.evaluate(() => window.firstDictatedWord === document.querySelector('[data-dictated-word]')));
      assert.deepEqual(await motionPage.evaluate(() => window.dictationMotion.words.slice(3)), [['continue',0],['here',28]]);
      await motionPage.getByRole('button',{name:'Stop dictation'}).click();
      await motionPage.getByRole('button',{name:'Voice dictation'}).waitFor();
      assert.equal(await animatedInput.inputValue(), 'Live dictated words continue here');
      await motionPage.close();

      await page.getByRole('group',{name:'Workspace mode'}).getByRole('button',{name:'Chat mode',exact:true}).click();
      await openLibrary(page,'Projects');
      const main=page.getByRole('main');
      await main.getByRole('searchbox',{name:'Filter projects by name or path'}).fill('missing-project');
      await main.getByText('No matching projects').waitFor();

      await page.evaluate(()=>{
        window.fixtureArtifacts={
          files:[{project:'/tmp/example',path:'release-notes.md',catalog:{origin:'project',base_project:'/tmp/example',modified_at:Date.now()}}],
          errors:['/tmp/missing-project: No such file or directory'],
        };
      });
      await openLibrary(page,'Artifacts');
      await main.getByRole('heading',{name:'Your library',exact:true}).waitFor();
      const card=main.getByRole('button',{name:'Preview release-notes.md'});
      await card.waitFor();
      await main.getByRole('button',{name:'Show as list'}).click();
      await main.getByRole('button',{name:'Show as grid'}).click();
      await card.locator('.artifact-thumbnail-paper').getByText(/Release checklist/).waitFor();
      assert.equal(await main.getByText('/tmp/missing-project',{exact:false}).isVisible(),false);
      await main.getByText('Show details').click();
      await main.getByText('/tmp/missing-project: No such file or directory',{exact:true}).waitFor();
      await main.getByRole('button',{name:'Filter artifacts'}).click();
      await page.getByRole('menuitem',{name:/Sort by/}).hover();
      const sortOption=page.getByRole('menuitemradio',{name:'Name',exact:true});
      await sortOption.waitFor();
      const box=await sortOption.boundingBox();
      // Traverse the submenu's pointer grace area instead of teleporting across it.
      await page.mouse.move(box.x+box.width/2,box.y+box.height/2,{steps:12});
      await sortOption.click();
      for (const type of ['Images','Any']) {
        await main.getByRole('button',{name:/^Type: /}).click();
        await page.getByRole('menuitemradio',{name:type,exact:true}).click();
        if(type==='Images') await main.getByText('No matching artifacts').waitFor();
      }
      await main.getByRole('button',{name:'Show as list'}).click();
      assert.equal(await card.locator('.artifact-thumbnail').count(),0);
      await main.getByRole('button',{name:'Docs',exact:true}).click();
      const outputFormat = page.locator('button[aria-label="Output format: Docs"]');
      const idleBackground = await outputFormat.evaluate(button => getComputedStyle(button).backgroundColor);
      await outputFormat.click();
      const outputMenu = page.getByRole('menu').filter({has: page.getByRole('menuitemradio', {name:/Editable document/})});
      await outputMenu.waitFor();
      assert.equal(await outputFormat.getAttribute('aria-expanded'), 'true');
      assert.notEqual(await outputFormat.evaluate(button => getComputedStyle(button).backgroundColor), idleBackground);
      assert.equal(await outputMenu.evaluate(menu => getComputedStyle(menu).animationName), 'none');
      await page.keyboard.press('Escape');
      await outputMenu.waitFor({state:'hidden'});


      await shortcuts.getByRole('button',{name:'Explore',exact:true}).click();
      await main.getByRole('heading',{name:'Your plugins'}).waitFor();
      await main.getByRole('button',{name:'Actions for plugin Docs fixture'}).waitFor();
      await main.locator('.installed-list .plugin-summary').first().click();
      await main.locator('details.mcp-server[open]').getByText('Docs',{exact:true}).first().waitFor();
      await main.getByRole('group',{name:'Plugin type'}).getByRole('button',{name:'All',exact:true}).click();
      await main.getByRole('searchbox',{name:'Search plugins and skills'}).fill('missing-plugin');
      await main.getByText('No matching plugins').waitFor();
      await main.getByRole('button',{name:'Add local plugin or skill'}).click();
      await page.getByRole('menuitem',{name:'Create skill'}).click();
      const skills=main.locator('.skill-library');
      await skills.getByLabel('Name',{exact:true}).fill('notes-test');
      await skills.getByLabel('Description').fill('Summarize meeting notes');
      await skills.getByLabel('Instructions').fill('# Notes');
      await skills.getByRole('heading',{name:'Notes',exact:true}).waitFor();
      await skills.getByRole('button',{name:'Save skill'}).click();
      await skills.getByRole('button',{name:'Edit',exact:true}).waitFor();
      await skills.getByRole('button',{name:'Code',exact:true}).click();
      await skills.locator('li').filter({hasText:'name: notes-test'}).waitFor();
      await skills.getByRole('button',{name:'Preview',exact:true}).click();
      await skills.getByRole('heading',{name:'Notes',exact:true}).waitFor();

      await page.evaluate(()=>{
        const fixture=(letter,title,project)=>({id:letter.repeat(32),mode:'code',title,folder:'/tmp/'+project,
          renamed:true,greeting:0,prompt:'',preset:'custom',connection:{baseUrl:'http://127.0.0.1:11478/v1',model:project},
          entries:[{id:letter,kind:'user',text:'Previous '+title}]});
        const one=fixture('e','Alpha session','alpha-project');
        const two=fixture('f','Beta session','beta-project');
        two.entries.push({id:'legacy-artifact-audit',kind:'code-audit',at:Number.MAX_SAFE_INTEGER,status:'complete',
          report:{rows:[{label:'Workspace comparison unavailable',status:'unknown',details:[]},
            {label:'Artifact checks',status:'observed',details:['passed · weather-clock.html · read back']}],
            summary:'Evidence collected',tasks:[],skills:[]}});

        sessionStorage.setItem('fixture/split-state',JSON.stringify({active:one.id,chats:[one,two]}));
      });
      await page.setViewportSize({width:1440,height:900});
      await page.reload();
      const actions=page.locator('.workspace-toolbar .header-actions');
      await actions.getByRole('button',{name:'Workspace panels'}).waitFor();
      assert.equal(await actions.getByRole('button',{name:'GEPA / HALO report',exact:true}).count(),0);
      await actions.getByRole('button',{name:'Workspace panels'}).evaluate(button=>button.click());
      await page.getByRole('menuitem',{name:'Split-screen…',exact:true}).click();
      const chooser=page.getByRole('dialog',{name:'Open in Split-screen'});
      await chooser.getByRole('textbox',{name:'Find a Code session'}).fill('beta-project');
      await chooser.getByRole('button',{name:/Beta session/}).click();
      const split=page.getByRole('main',{name:'Code Split-screen'});
      const alpha=split.getByRole('region',{name:'Code session Alpha session'});
      const beta=split.getByRole('region',{name:'Code session Beta session'});
      await alpha.getByText('Previous Alpha session').waitFor();
      await beta.getByText('Previous Beta session').waitFor();
      const alphaInput=alpha.getByRole('textbox',{name:'Task'});
      const betaInput=beta.getByRole('textbox',{name:'Task'});
      const alphaPrompt = 'Проверь изменения\nAllowed files: src/**\nRun `npm test`';
      await alphaInput.fill(alphaPrompt);
      await betaInput.fill('Beta task');
      assert.equal(await alphaInput.inputValue(),alphaPrompt);
      assert.equal(await betaInput.inputValue(),'Beta task');
      await alpha.getByRole('button',{name:'Send',exact:true}).click();
      await beta.getByRole('button',{name:'Send',exact:true}).click();
      await beta.getByText('Review Beta operation').waitFor();
      assert.match(await alpha.locator('.context-meter').getAttribute('title'),/25%/);
      assert.match(await beta.locator('.context-meter').getAttribute('title'),/75%/);
      assert.equal(await alpha.getByText('Review Beta operation').count(),0);
      await beta.getByRole('button',{name:/Allow once/}).click();
      assert.deepEqual(await page.evaluate(()=>window.approvalDecision),{sessionId:'f'.repeat(32),id:77,allow:true,forSession:false});
      assert.deepEqual(await page.evaluate(()=>window.splitRequests),[
        {sessionId:'e'.repeat(32),prompt:alphaPrompt,model:'alpha-project',background:false},
        {sessionId:'f'.repeat(32),prompt:'Beta task',model:'beta-project',background:false},
      ]);
      const phaseNote=alpha.getByText('Проверка источников завершена.',{exact:true});
      assert.equal(await phaseNote.count(),0);
      assert.equal(await beta.getByText('Проверка источников завершена.',{exact:true}).count(),0);
      const checkpoint=alpha.getByRole('article',{name:'Agent update'}).filter({hasText:'Handoff read. Initial findings are available.'});
      const continuing=alpha.locator('[data-live-turn-phase]');
      await continuing.locator('.anna-thinking').waitFor();
      await checkpoint.waitFor();
      assert.equal(await alpha.getByText('Handoff read. Initial findings are available.',{exact:true}).count(),1);
      await page.evaluate(()=>Object.values(window.finishSplit).forEach(finish=>finish()));
      await alpha.getByText('Alpha result').waitFor();
      await beta.getByText('Beta result').waitFor();
      await beta.getByLabel('Working directory: /tmp/beta-next',{exact:true}).waitFor();
      assert.equal(await page.evaluate(()=>window.betaAutoWorkspace),true);
      await page.waitForFunction(()=>JSON.parse(localStorage.getItem('agent-harness/workbench/v1')).chats
        .find(chat=>chat.id==='f'.repeat(32))?.folder==='/tmp/beta-next');
      assert.equal(await beta.getByRole('region',{name:'Task check result'}).count(),1); // Only the legacy artifact audit remains.
      assert.equal(await alpha.getByText('Beta result').count(),0);
      assert.equal(await beta.getByText('Alpha result').count(),0);
      await alpha.getByRole('status').filter({hasText:'Checking task result'}).waitFor();
      await page.evaluate(()=>window.finishAudit());
      await continuing.waitFor({state:'hidden'});
      await checkpoint.waitFor();
      assert.equal(await checkpoint.count(),1, 'narration stays outside the later check group');
      await alpha.locator('.finished-activity button').first().click();
      await checkpoint.waitFor();
      await alpha.locator('.thought-trace[data-phase=actions] button').first().click();
      await phaseNote.waitFor();
      await alpha.locator('.finished-activity button').first().click();
      const audit=alpha.getByRole('region',{name:'Task check result'});
      await audit.waitFor();
      assert.equal(await audit.getAttribute('data-tone'), 'issue');
      await audit.getByText('Есть ошибки', {exact:true}).waitFor();
      await audit.getByText('Есть изменения за пределами разрешённых файлов.', {exact:true}).waitFor();
      await audit.getByText('Проверка задачи',{exact:true}).click();
      await audit.getByText('Вне области · outside.txt',{exact:true}).waitFor();
      await audit.getByText('Успешно · npm test',{exact:true}).waitFor();
      await audit.getByText('Пройдено · City search shows weather',{exact:true}).waitFor();
      assert.equal(await audit.getByText('Ошибка · City search shows weather',{exact:true}).count(),0);
      const artifactAudit = beta.getByRole('region',{name:'Task check result'});
      await artifactAudit.getByText('Partially verified',{exact:true}).waitFor();
      await artifactAudit.getByText('Some checks passed. The rest are unverified.',{exact:true}).waitFor();
      assert.equal(await artifactAudit.getAttribute('data-tone'), 'neutral');
      await audit.getByRole('button',{name:'Подготовить запрос на проверку'}).click();
      await audit.getByText('Добавлено в черновик').waitFor();
      await audit.getByRole('button',{name:'Отключить',exact:true}).click();
      assert.equal(await audit.getByRole('button',{name:'Оставить включёнными'}).count(),0);
      assert.equal(await page.evaluate(()=>JSON.parse(localStorage.getItem('agent-harness/workspace-preferences/v1')).codeAudit),'off');


      const splitDivider=split.getByRole('separator',{name:'Resize Code sessions'});
      assert.equal(await splitDivider.getAttribute('aria-orientation'),'vertical');
      const original=(await alpha.boundingBox()).width;
      const edge=await splitDivider.boundingBox();
      const centerY=edge.y+edge.height/2;
      await page.mouse.move(edge.x+edge.width/2,centerY);
      await page.mouse.down();
      await page.mouse.move(edge.x+65,centerY,{steps:5});
      await page.mouse.up();
      assert.ok((await alpha.boundingBox()).width>original+40);
      const grip=await alpha.getByRole('button',{name:'Move Alpha session'}).boundingBox();
      const other=await beta.boundingBox();
      await page.mouse.move(grip.x+grip.width/2,grip.y+grip.height/2);
      await page.mouse.down();
      await page.mouse.move(other.x+other.width/2,grip.y+grip.height/2,{steps:8});
      await page.mouse.up();
      assert.ok((await beta.boundingBox()).x<(await alpha.boundingBox()).x);

      await betaInput.fill('Beta unsent draft');
      await page.evaluate(()=>window.dispatchEvent(new Event('pagehide')));
      await page.reload();
      await betaInput.waitFor();
      assert.equal(await betaInput.inputValue(),'Beta unsent draft');
      await audit.waitFor();
      assert.equal(await audit.getByRole('button',{name:'Keep checks on'}).count(),0);

      assert.ok((await beta.boundingBox()).x<(await alpha.boundingBox()).x);
      await page.setViewportSize({width:390,height:844});
      await page.waitForFunction(()=>document.querySelector('.session-split-divider')?.getAttribute('aria-orientation')==='horizontal');
      const ratio=Number(await splitDivider.getAttribute('aria-valuenow'));
      await splitDivider.press('ArrowDown');
      assert.equal(await splitDivider.evaluate(divider=>getComputedStyle(divider).outlineWidth),'2px');
      assert.ok(Number(await splitDivider.getAttribute('aria-valuenow'))>ratio);
      assert.ok((await beta.boundingBox()).y<(await alpha.boundingBox()).y);
      await page.setViewportSize({width:1440,height:900});
      await alpha.getByRole('button',{name:'Close Alpha session pane'}).click();
      await split.waitFor({state:'hidden'});
      const workspaceTask = page.getByRole('textbox',{name:'Task'});
      assert.equal(await workspaceTask.inputValue(),'Beta unsent draft');
      await workspaceTask.fill('Inspect neighboring repository');
      await workspaceTask.press('Enter');
      const switchToNeighbor = page.getByRole('button',{name:'Open this repository in Code',exact:true});
      await switchToNeighbor.click();
      await page.waitForFunction(() => window.workspaceSwitch?.path === '/tmp/neighbor-repo');
      await switchToNeighbor.waitFor({state:'hidden'});
      assert.equal(await workspaceTask.inputValue(),'Inspect neighboring repository');
      assert.equal(await page.evaluate(()=>window.workspaceGuardRuns),1);
      await workspaceTask.fill('Check the selected repository');
      await workspaceTask.press('Enter');
      await page.getByText('Next step: confirm access.',{exact:false}).waitFor();
      await page.getByRole('button',{name:'Stop',exact:true}).waitFor({state:'hidden'});
      await page.getByLabel('Working directory: /tmp/neighbor-repo',{exact:true}).waitFor();
      const placeholder = await workspaceTask.getAttribute('placeholder');
      assert.ok(placeholder?.startsWith('Ask about your code'),placeholder);
      const branchSource = sidebar.getByRole('group',{name:'Recent sessions'})
        .getByRole('button',{name:'Actions for Beta session',exact:true});
      await branchSource.click();
      await page.getByRole('menuitem',{name:'Branch session',exact:true}).click();
      await page.getByText('Beta session · Branch',{exact:true}).first().waitFor();
      assert.equal(await page.evaluate(()=>window.branchedCode.source),'f'.repeat(32));
      await page.getByRole('region',{name:'Activity'}).getByText('Previous Beta session',{exact:true}).waitFor();
      await page.keyboard.press('Meta+,');
      console.log(engine+': catalog search, project filter, gallery, Docs starter and plugin filter passed');
      console.log(engine+': decision, project panes, side-by-side file preview and empty session reuse passed');
      console.log(engine+': Code Split-screen routes both turns, keeps approvals local and supports dragging, resizing and restoration');
    } finally { await browser.close(); }
  }
} finally { await new Promise(resolve=>server.close(resolve)); }
