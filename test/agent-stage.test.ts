// Run with node_modules/.bin/jiti test/agent-stage.test.ts
import assert from 'node:assert/strict';
import { liveTurnPhase } from '../ui/activity-phases';
import { stageStatus, currentDesignAction, groupStages, operational, stageLabel, waitingLabel, webDesignTarget } from '../ui/agent-stage';
import type { TraceEntry, ToolActivity } from '../ui/activity-trace';

const edit = (id: string): ToolActivity => ({
  kind: 'tool', id, at: 1, callId: id, name: 'replace_text', input: '{}',
  fileAction: { verb: 'Edit', path: '/private/fixture/Page.html' },
});
const saved = { ...edit('1'), status: 'succeeded' as const };
const trace: TraceEntry = { kind: 'trace', id: 't', outcome: 'running', startedAt: 0, duration: 10, steps: [
  { id: 'task', kind: 'task-start', mode: 'start', at: 0 },
  saved, { id: 'note', kind: 'user-message', at: 2 },
  { ...saved, id: '2' }, edit('3'),
] };
const stages = groupStages(trace, [
  { id: 'start', kind: 'task-start', mode: 'start', text: 'Start' },
  { id: 'update', kind: 'agent-message', text: 'Next' },
]);
assert.deepEqual(stages.flatMap(stage => stage.steps), trace.steps);
assert.deepEqual(stages.flatMap(stage => stage.after.map(entry => entry.id)), ['start', 'update']);
assert.deepEqual(stages.filter(stage => stage.steps.some(operational)).map(stage => stageLabel(stage.steps, true, true)),
  ['Доработка дизайна', 'Доработка дизайна ×2']);
assert.equal(currentDesignAction(trace, true), 'Дорабатываю Page.html');
assert.equal(currentDesignAction({ ...trace, steps: [saved] }, true), undefined);
assert.equal(stageLabel([saved, { ...edit('2'), status: 'failed' }], true, false), 'Tool failed');
assert.equal(stageLabel([saved, { ...edit('2'), name: 'inspect_preview', status: 'permission_denied' }], true, false), 'Permission denied');
assert.equal(stageLabel([{ ...edit('2'), status: 'outcome_unknown' }], true, true), 'Результат неизвестен');
assert.equal(stageLabel([saved, { kind: 'artifact-check', id: 'check', at: 3, method: 'read_back', path: 'Page.html',
  status: 'blocked', error: 'Unavailable' }], true, false), 'Design not verified');
assert.equal(stageLabel([{ ...saved, name: 'write_artifact' }, { kind: 'text', id: 'text', at: 4 }], true, false),
  'Designing, Finishing up');
assert.deepEqual([0, 6000, 12000].map(time => waitingLabel(time, false)), ['Sautéing…', 'Thinking…', 'Still thinking…']);
assert.equal(waitingLabel(12000, true), 'Ещё думаю…');
assert.equal(webDesignTarget('{"source":'), undefined);
assert.equal(webDesignTarget('{"name":"../foo"}'), undefined);
assert.deepEqual(webDesignTarget(JSON.stringify({ source: 'a'.repeat(20000), name: 'alpha', revision: 'rev' })),
  { path: 'alpha.webapp.html', refining: true });
const thinking: TraceEntry = { ...trace, steps: [{ id: 'r', kind: 'reasoning', text: 'fixture', at: 4000 }] };
const phase = (status: string) => liveTurnPhase({ status, permission: null }, thinking);
for (const design of [true, false]) {
  assert.equal(stageStatus(phase('Thinking'), thinking, design, false, 10000), 'Thinking…');
  assert.equal(stageStatus(phase('Thinking'), thinking, design, true, 15500), 'Ещё думаю…');
  assert.equal(stageStatus(phase('Retrying request'), thinking, design, true, 15500), 'Повторяю запрос…');
  assert.equal(stageStatus(phase('Compacting context'), thinking, design, false, 15500), 'Compacting context…');
  assert.equal(stageStatus(phase('Responding'), thinking, design, false, 15500), 'Writing response…');
}
console.log('Agent stage tests passed');
