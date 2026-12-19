"""Run a disposable macOS fixture built with memory-restart/prepare.py and barrier.py."""
import json
import os
from pathlib import Path
import plistlib
import subprocess
import sys
import time

app, out = (Path(arg).resolve() for arg in sys.argv[1:3])
model = sys.argv[3]
assert model in ("qwen", "luna")
identifier = plistlib.loads((app / "Contents/Info.plist").read_bytes())["CFBundleIdentifier"]
if not identifier.startswith("com.mrtalecky.memorytrial"):
    raise SystemExit("Only run this test in an isolated test bundle.")
out.mkdir(exist_ok=False, parents=True)
project = out / "repo"
project.mkdir()
profile = Path.home() / "Library/Application Support" / identifier
if (profile / "code-tasks").exists():
    raise SystemExit("Build a fresh isolated profile for each model")
(project / "note.txt").write_text("Before\n")
for marker in ("alpha.txt", "beta.txt"):
    (project / marker).write_text("R21-4043\n")
for args in [["init", "-q"], ["add", "."], ["-c", "user.name=Trial", "-c",
        "user.email=trial@example.org", "-c", "commit.gpgsign=false",
        "-c", "core.hooksPath=", "commit", "-qm", "base"]]:
    subprocess.run(["git", *args], cwd=project, check=True)


def ready(phase, start):
    for file in (profile / "code-tasks").glob("*.json"):
        if file.stat().st_mtime < start:
            continue
        rows = json.loads(file.read_text())["group"]["entries"]

        def has(name, state):
            return any(name in r["task"] and r["status"] == state for r in rows)

        if not (has("alpha.txt", "reported") and has("beta.txt", "pending")):
            continue
        if phase == "start":
            return has("note.txt", "reported")
        pending = profile / "worktree-reviews" / file.stem / "pending"
        return any(pending.glob("*.json"))
    return False


def run(phase, name=None):
    interrupt = phase in ("start", "draft")
    started = time.time()
    env = dict(os.environ, MEMORY_PROJECT=str(project),
               MEMORY_TRIAL=phase if phase == "seed" else model + "/" + phase)
    with (out / (name or phase)).open("x") as log:
        proc = subprocess.Popen([str(app / "Contents/MacOS/annacode")],
                                env=env, stdout=log, stderr=subprocess.STDOUT)
        try:
            if not interrupt:
                assert proc.wait(timeout=1200) == 0, phase
                return
            while proc.poll() is None and time.time() - started < 300:
                if ready(phase, started):
                    proc.kill()
                    proc.wait()
                    return
                time.sleep(0.25)
            raise RuntimeError("Missed interruption point " + phase)
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait()


run("seed")
run("answers", "after")
run("start")
run("resume")
(project / "beta.txt").write_text("R21-4042\n")
run("stale")
(project / "beta.txt").write_text("R21-4043\n")
run("resume", "fixed")
run("draft")
run("resume", "restore")
run("pick", "selected")
subprocess.run([sys.executable, str(Path(__file__).with_name("check.py")), str(out), model], check=True)
