import { useState } from 'react';
import { ArrowUpRight, CircleCheck, CircleHelp, FileSearch, TriangleAlert } from 'lucide-react';
import { desktopGuide } from './site.js';

const samples = [
  ['Verified', 'Only allowed files changed. The checks passed.', 'src/search.ts', 'Passed after the last edit', 'Allowed files matched', 'pass'],
  ['Edited later', 'Files changed after verification. Run the check again.', 'src/search.ts', 'Passed before the last edit', 'Allowed files matched', 'unknown'],
  ['Outside scope', 'Changes went outside the allowed files.', 'config/routes.ts', 'Passed after the last edit', 'Outside the allowed files', 'fail'],
  ['CI missing', 'Local tests passed. CI is unverified for this commit.', 'src/search.ts', 'Local result only', 'Allowed files matched', 'unknown'],
];

export function TaskCheck() {
  const [index, setIndex] = useState(1);
  const [label, result, path, command, scope, tone] = samples[index];
  const Status = tone === 'pass' ? CircleCheck : tone === 'fail' ? TriangleAlert : CircleHelp;
  const File = tone === 'fail' ? TriangleAlert : CircleCheck;
  const Test = index === 1 ? CircleHelp : CircleCheck;
  return <section className="wrap evidence-demo" id="task-check" aria-labelledby="evidence-title">
    <div>
      <span className="evidence-kicker"><FileSearch size={16}/> Code · Blastcheck</span>
      <h2 id="evidence-title">Did the tests run after the last edit?</h2>
      <p>Set a file boundary and name the checks you expect. AnnaCode compares local changes with the recorded steps. Open a file or draft a follow-up right from the result.</p>
      <a href={desktopGuide + '#task-check'}>How task checks work <ArrowUpRight size={16}/></a>
    </div>
    <div className="evidence-play">
      <div role="group" aria-label="Task check examples">{samples.map(([name], i) =>
        <button key={name} onClick={() => setIndex(i)} aria-pressed={i === index}>{name}</button>)}</div>
      <div className="evidence-note"><span>Example task</span><code>Allowed files: src/**</code><code>Required check: npm test</code><code>{index === 3 ? 'Required check: CI pipeline' : ' '}</code></div>
      <div className="evidence-report" aria-live="polite" aria-atomic="true" data-tone={tone}>
        <strong><Status size={19} aria-hidden="true"/>Task check <small>{label}</small></strong>
        <p>{result}</p>
        <div><File size={16} aria-hidden="true"/><code>{path}</code><span>{scope}</span></div>
        <div><Test size={16} aria-hidden="true"/><code>npm test</code><span>{command}</span></div>
      </div>
    </div>
  </section>;
}
