"""Warm HALO's WASM environment and check every file against Pyodide's lock."""
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile

root = Path(sys.argv[1]).resolve()
sys.path.insert(0, str(root / "halo"))
from engine.sandbox.sandbox import _resolve_required_wheels, _WHEEL_BASE_URL, _PYODIDE_VERSION

dest = root / "cache/npm/registry.npmjs.org/pyodide" / _PYODIDE_VERSION
cache = Path.home() / "Library/Caches/annacode-build" / _PYODIDE_VERSION
cache.mkdir(parents=True, exist_ok=True)
lock = json.loads((dest / "pyodide-lock.json").read_text())["packages"]
digests = {item["file_name"]: item["sha256"] for item in lock.values()}


def fetch(name):
    if Path(name).name != name or not name.endswith(".whl"):
        raise ValueError(name)
    path = cache / name
    if not path.exists() or hashlib.sha256(path.read_bytes()).hexdigest() != digests[name]:
        with tempfile.TemporaryDirectory(dir=cache) as tmp:
            wheel = Path(tmp) / name
            subprocess.run(["/usr/bin/curl", "--retry", "3", "--max-time", "90", "-fsSL",
                            _WHEEL_BASE_URL + name, "-o", str(wheel)], check=True)
            if hashlib.sha256(wheel.read_bytes()).hexdigest() != digests[name]:
                raise ValueError("Pyodide dependency hash mismatch: " + name)
            wheel.replace(path)
    (dest / name).write_bytes(path.read_bytes())


with ThreadPoolExecutor(max_workers=4) as pool:
    list(pool.map(fetch, _resolve_required_wheels(dest)))
