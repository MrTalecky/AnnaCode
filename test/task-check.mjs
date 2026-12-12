import assert from 'node:assert/strict';
import { rolldown } from 'rolldown';
const bundle = await rolldown({input:'ui/code-audit.ts'});
const {output:[{code}]} = await bundle.generate({format:'esm'});
await bundle.close();
const {codeAuditReport} = await import('data:text/javascript;base64,'+Buffer.from(code).toString('base64'));
const files={coverage:'complete', file_count:1,files:[{path:'src/map.ts',change:'modified'}]};
const run=(executable='npm',args=['test'],status='succeeded',result='exit status: 0') =>
  ({kind:'tool',name:'run_check',input:JSON.stringify({executable,args}),status,result});
const write={kind:'tool',name:'replace_text',status:'succeeded'};
const audit=(steps,extra='',evidence=files,task='Allowed files: src/**\nRequired check: npm test') =>
  codeAuditReport(evidence,[task+'\n'+extra],steps).verdict;
assert.equal(audit([run()]),'pass');
assert.equal(audit([run(),write]),'unverified');
assert.equal(audit([run(),write,run()]),'pass');
assert.equal(audit([run()],'Required check: CI pipeline'),'unverified');
assert.equal(audit([run()],'Required check: pytest'),'unverified');
assert.equal(audit([run()],'Required check: release QA'),'unverified');
assert.equal(audit([run()],'',{...files,coverage:'partial'}),'unverified');
assert.equal(audit([run()],'',files,'Run npm test'),'unverified');
assert.equal(audit([run('npm',['test','--help'])]),'unverified');
assert.equal(audit([run(),run('npm',['test'],'failed','exit status: 1')]),'fail');
assert.equal(audit([run('npm',['test'],'failed','permission denied')]),'unverified');
assert.equal(audit([run()],'',{...files,files:[{path:'other/map.ts',change:'added'}]}),'fail');
console.log('Task check evidence tests passed');
