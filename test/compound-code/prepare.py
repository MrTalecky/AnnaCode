"""Build only inside a fresh disposable tree. The installed app supplies assets only."""
from pathlib import Path
import os
import plistlib
import secrets
import shutil
import subprocess
import sys

w = Path(sys.argv[1]).resolve()
source = w / "app"
installed = Path("/Applications/AnnaCode.app")
subprocess.run([sys.executable, "test/memory-restart/prepare.py", source], check=True)
shutil.copy("test/compound-code/trial.js", source/"ui")
(source/"node_modules").symlink_to(Path("node_modules").resolve(), target_is_directory=True)
runtime = Path("resources/optimization/runtime.tar.gz")
shutil.copy(installed/"Contents/Resources"/runtime, source/"src-tauri"/runtime)
providers = source/"src-tauri/src/providers.rs"
code = providers.read_text()
marker = "                if self.catalog == Some(ModelCatalog::Custom)\n                    && let Ok(account) = custom_account(&self.base_url)"
assert code.count(marker) == 1
providers.write_text(code.replace(marker, """                if self.model=="openai/gpt-6-luna" && self.base_url=="https://openrouter.ai/api/v1" {
                    return provider.with_api_key(&optimization_key()?).map(ModelProvider::OpenAi);
                }
""" + marker))
subprocess.run(["node_modules/.bin/vite", "build"], cwd=source, check=True)
subprocess.run(["cargo", "build", "--locked", "-p", "annacode", "--bin", "annacode"],
               env=dict(os.environ, CARGO_TARGET_DIR=str(w/"target")), cwd=source, check=True)
for model in ["luna", "qwen"]:
    bundle = w / (model + ".app")
    if bundle.exists():
        raise FileExistsError(bundle)
    subprocess.run(["ditto", installed, bundle], check=True)
    plist = bundle / "Contents/Info.plist"
    info = plistlib.loads(plist.read_bytes())
    info["CFBundleIdentifier"] = "com.mrtalecky.memorytrial" + secrets.token_hex(6)
    plist.write_bytes(plistlib.dumps(info))
    shutil.copy(w/"target/debug/annacode", bundle/"Contents/MacOS/annacode")
    subprocess.run(["codesign", "--force", "--sign", os.getenv("TRIAL_SIGN_IDENTITY","-"),
                    "--entitlements", "src-tauri/Entitlements.plist", bundle], cwd=source, check=True)
