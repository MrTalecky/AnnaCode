"""Instrument a disposable memory-restart copy only. Never change the actual checkout."""
import json
from pathlib import Path
import shutil
import sys

app = Path(sys.argv[1]).resolve()
config = app/'src-tauri/tauri.conf.json'
settings = json.loads(config.read_text())
if not settings['identifier'].startswith('com.mrtalecky.memorytrial'):
    raise SystemExit('Run test/memory-restart/prepare.py first')
settings['app']['windows'][0].update(visible=False, focus=False)
config.write_text(json.dumps(settings))
shutil.copy(Path(__file__).with_name('trial.js'), app/'ui/trial.js')
src = Path('crates/harness-core/src')
for source in src.glob('*.rs'):
    shutil.copy(source, app/source)


# A real WebView is required, but the disposable runner must not take
# focus or add a new Dock icon on every restart. Keep preparation idempotent.
entry = app/'src-tauri/src/main.rs'
setup = '.setup(|app| {'
background = '''
            #[cfg(target_os = "macos")]
            {
                app.set_activation_policy(tauri::ActivationPolicy::Accessory);
                app.set_dock_visibility(false);
            }'''
source = entry.read_text()
assert source.count(setup) == 1
if background not in source:
    entry.write_text(source.replace(setup, setup + background))


def insert(name, anchor, code):
    path = app/(name if isinstance(name, Path) else src/name)
    text = path.read_text()
    assert text.count(anchor) == 1, anchor
    path.write_text(text.replace(anchor, code + '\n' + anchor))


# A single truncated SSE response on a loopback socket. Never forward a key,
# request body or provider headers to the fault server.
insert('openai.rs', '        let (mut response, first) = transport::send(builder, self.policy).await?;', r'''
        static CUT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        static TIMEOUTS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        if crate::context::AFTER_HANDOFF.load(std::sync::atomic::Ordering::SeqCst)
            && TIMEOUTS.fetch_add(1, std::sync::atomic::Ordering::SeqCst) < 3 {
            eprintln!("TRIAL timeout");
            return Err("Timed out waiting for the first model event. Check the provider or increase First response.".into());
        }
        let builder = if let Ok(port) = std::env::var("TRIAL_PORT")
            && std::path::Path::new(&std::env::var("MEMORY_PROJECT").unwrap()).join("../failed.run").exists()
            && !CUT.swap(true, std::sync::atomic::Ordering::SeqCst) {
            self.client.post(format!("http://127.0.0.1:{port}/cut"))
        } else { builder };
''')
# Load a neutral, bulky piece of old history so even a short model turn
# has enough movable text. No task, tool results or steering are synthesized.
insert('lib.rs', '    user_message_ids.push((messages.len() - 1, input.id.clone()));', '''
    if std::env::var_os("TRIAL_PORT").is_some() {
        messages.push(Message::Assistant(Reply {
            text: "Archived display sample. ".repeat(600), ..Default::default()
        }));
    }
''')
# Force real summarization of the prior tool exchange at the next steering boundary.
insert('context.rs', '        if before <= trigger ||', '''
        let force = std::env::var_os("TRIAL_PORT").is_some()
            && std::path::Path::new(&std::env::var("MEMORY_PROJECT").unwrap()).join("../failed.run").exists()
            && matches!(history.last(), Some(Message::User(_)));
        let force = force && !AFTER_HANDOFF.load(std::sync::atomic::Ordering::SeqCst);
        if force { trigger = 0; }
''')
insert('context.rs', '        let advance = choose_prefix', '        let target = if force { 0 } else { target };')
insert('context.rs', '        Ok(Some(next))', '''
        if force && std::env::var_os("TRIAL_LIVE").is_some() {
            AFTER_HANDOFF.store(true, std::sync::atomic::Ordering::SeqCst);
        } else if force {
            eprintln!("TRIAL barrier");
            tokio::time::sleep(std::time::Duration::from_secs(90)).await;
        }
''')

with (app/src/'context.rs').open('a') as source:
    source.write("\npub(crate) static AFTER_HANDOFF: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);\n")

# Optional noninteractive evaluation. Pipe an already authorized evaluation
# credential directly to the isolated client. No keys in tool environments.
providers = Path('src-tauri/src/providers.rs')
shutil.copy(providers,app/providers)
insert(providers, '                let provider = OpenAiProvider::new(&self.base_url, &self.model)?;', '''
                if self.base_url == "https://openrouter.ai/api/v1" && self.model == "openai/gpt-6-luna"
                    && std::env::var_os("TRIAL_STDIN").is_some() {
                    let mut key = String::new();
                    std::io::stdin().read_line(&mut key).map_err(|_| "Evaluation key unavailable")?;
                    return OpenAiProvider::new(&self.base_url, &self.model)?.with_api_key(key.trim()).map(ModelProvider::OpenAi);
                }
''')
