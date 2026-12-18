"""Instrument a disposable source copy only. Run from repository root on macOS."""
import json
from pathlib import Path
import secrets
import shutil
import sys

out = Path(sys.argv[1]).resolve()
out.mkdir(parents=True, exist_ok=True)
if any(out.iterdir()):
    raise SystemExit("Use an empty directory")
for name in ["ui", "crates", "scripts", "src-tauri", "evals", "test/probe-recovery"]:
    shutil.copytree(name, out/name, ignore=shutil.ignore_patterns("target", "node_modules", ".git"))
for name in ["package.json", "package-lock.json", "tsconfig.json", "vite.config.ts", "Cargo.toml", "Cargo.lock"]:
    shutil.copy(name, out/name)
config = out/"src-tauri/tauri.conf.json"
settings = json.loads(config.read_text())
settings["identifier"] = "com.mrtalecky.memorytrial" + secrets.token_hex(6)
config.write_text(json.dumps(settings))
html = out/"ui/index.html"
html.write_text(html.read_text().replace("/main.tsx", "/trial.js"))
shutil.copy("test/memory-restart/trial.js", out/"ui")
main = out/"src-tauri/src/main.rs"
main.write_text(main.read_text().replace("tauri::generate_handler![", "tauri::generate_handler![memory_trial,") + r"""
#[tauri::command]
fn memory_trial(line: String, app: tauri::AppHandle) -> (String,String) {
    eprintln!("TRIAL {line}");
    if line == "done" || line == "failed" { app.exit(if line == "done" { 0 } else { 1 }); }
    (std::env::var("MEMORY_TRIAL").unwrap_or_default(),
     std::env::var("MEMORY_PROJECT").unwrap_or_default())
}
""")
print(settings["identifier"])
