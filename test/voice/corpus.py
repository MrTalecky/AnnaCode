"""Rebuild paired fixtures locally. Never collect microphone or project data."""
import hashlib
import json
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path
from urllib.request import urlopen

REV = "70bb2e84b976b7e960aa89f1c648e09c59f894dd"
ROOT = Path(sys.argv[1])
ROOT.mkdir(exist_ok=True, parents=True)
rows = []


def pcm(data):
    return subprocess.check_output(["ffmpeg", "-v", "error", "-i", "-", "-ar",
                                    "16000", "-ac", "1", "-f", "f32le", "-"], input=data)


def add(group, reference, data, source, terms=()):
    name = f"{group}-{len(rows):03}"
    (ROOT / (name + ".pcm")).write_bytes(data)
    rows.append(dict(id=name, group=group, reference=reference, terms=terms,
                     sha256=hashlib.sha256(data).hexdigest(), source=source))


def fleurs(locale):
    base = f"https://huggingface.co/datasets/google/fleurs/resolve/{REV}/data/{locale}/"
    tsv = urlopen(base + "test.tsv", timeout=90).read().decode()
    labels = {row[1]: row[2] for row in (line.split("\t") for line in tsv.splitlines())}
    seen = set()
    with urlopen(base + "audio/test.tar.gz", timeout=120) as stream, tarfile.open(fileobj=stream, mode="r|gz") as archive:
        for entry in archive:
            name = Path(entry.name).name
            label = labels.get(name)
            if entry.isfile() and label and label not in seen:
                add(locale[:2], label, pcm(archive.extractfile(entry).read()), name)
                seen.add(label)
                if len(seen) == 20:
                    return
    raise ValueError(locale)


def speak(voice, text, speed):
    with tempfile.TemporaryDirectory() as folder:
        path = Path(folder) / "speech.aiff"
        subprocess.run(["say", "-v", voice, "-r", str(speed), "-o", str(path), text], check=True)
        return pcm(path.read_bytes())


def mixed():
    for i, line in enumerate(Path(__file__).with_name("mixed.txt").read_text().splitlines()):
        parts = line.split("|")
        speed = [150, 178, 205][i % 3]
        # Both mixed pronunciation by one speaker and a synthetic switch between native voices.
        if i % 2:
            data = speak("Milena", "".join(parts), speed)
            group = "single"
        else:
            data = b"".join(speak("Samantha" if j % 2 else "Milena", p, speed)
                            for j, p in enumerate(parts) if p.strip())
            group = "switch"
        add(group, "".join(parts), data, f"say-{speed}", parts[1::2])


for locale in ["ru_ru", "en_us"]:
    fleurs(locale)
mixed()
assert len(rows) == len({row["sha256"] for row in rows}) == 100
(ROOT / "corpus.json").write_text(json.dumps(rows, ensure_ascii=False, indent=2))
