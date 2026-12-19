"""Insert deterministic suspension points into the isolated test copy only."""
import json
from pathlib import Path
import sys
root = Path(sys.argv[1]).resolve()
assert root != Path.cwd().resolve() and json.loads((root/'src-tauri/tauri.conf.json').read_text())['identifier'].startswith('com.mrtalecky.memorytrial')
path = root/'crates/harness-core/src/subagent.rs'
text = path.read_text()
for line,condition in [
    ('let provider = provider.agent_provider(role).unwrap_or(provider);', 'job.task.ends_with("beta.txt") && (phase.ends_with("/start") || phase.ends_with("/draft"))'),
    ('tree.checkpoint(store, review_id)?;', 'phase.ends_with("/draft")')
]:
    assert text.count(line) == 1
    text = text.replace(line, line + '''
    let phase = std::env::var("MEMORY_TRIAL").unwrap_or_default();
    if ''' + condition + ''' { std::future::pending::<()>().await; }''')
path.write_text(text)
