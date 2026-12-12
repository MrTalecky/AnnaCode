import { desktopGuide } from './site.js';

export function Blastcheck() {
  return <>
    <p>Blastcheck adds a <strong>Task check</strong> report to completed Code turns. It compares the files changed during the turn with the scope you declared and checks the recorded command results.</p>
    <h2>Run your first task check</h2>
    <ol>
      <li>Enable <strong>Check completed Code tasks</strong> in <strong>Settings → Assistant</strong>.</li>
      <li>Open a Code session in a Git project. For this example, use a project with an npm test script and adjust the paths to match its layout.</li>
      <li>Send the request below. Use the exact command you want recorded. Put each additional command on its own <code>Required check:</code> line.</li>
      <li>When the turn finishes, expand <strong>Task check</strong> in the conversation. Review the changed files and the checks before accepting the result.</li>
    </ol>
    <pre><code>{`Fix the empty search state and run the test suite.
Allowed files: src/search/**, tests/search/**
Required check: npm test`}</code></pre>
    <p>List both the implementation and test paths so the report can flag changes elsewhere. Review tool approvals as usual while the agent works.</p>
    <h2>Read the evidence</h2>
    <dl className="docs-results">
      <dt>Changes within scope and checks passed</dt>
      <dd>The observed file changes matched the declared paths, and the required commands passed after the last recorded edit.</dd>
      <dt>Required command failed or is missing</dt>
      <dd>Review the command output for a failure. If evidence for the exact command is missing, ask the agent to run it and review the new result.</dd>
      <dt>A file changed outside scope</dt>
      <dd>Open the flagged file from the report. Review the diff and decide whether to keep the change or ask the agent to revise it.</dd>
      <dt>Files changed after the check</dt>
      <dd>The earlier run is stale. Rerun the required command after the final edit.</dd>
      <dt>Evidence is incomplete</dt>
      <dd>A missing scope, partial snapshot or unknown requirement leaves the result unverified. For remote CI, open the provider’s pipeline and verify the status for the exact commit.</dd>
    </dl>
    <p><a href="/#task-check">Try the interactive examples on the homepage</a>.</p>
    <h2>What the report covers</h2>
    <p>The report covers one completed turn. For later edits, run fresh checks. Blastcheck compares before and after snapshots locally. Git-ignored paths are excluded, and private, Plan and chat-only turns skip these snapshots.</p>
    <p>Snapshot limits are 6,000 paths, 8 MiB per file and 96 MiB of file contents. Reports show up to 250 changed paths. Use a smaller task if the report indicates incomplete coverage.</p>
    <h2>Follow up from the report</h2>
    <p>Open a changed file to inspect it or draft a follow-up from the report. Review the draft before sending it. A useful follow-up names the unresolved check and repeats the file scope.</p>
    <pre><code>{`Rerun the required test after the last edit.
Allowed files: src/search/**, tests/search/**
Required check: npm test`}</code></pre>
    <p><a href={desktopGuide + '#task-check'}>Desktop reference and Blastcheck source details</a></p>
  </>;
}
