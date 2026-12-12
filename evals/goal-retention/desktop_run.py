"""Isolated desktop runner. Only the single-use loopback meter holds the API key."""
import http.client
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import os
from pathlib import Path
import secrets
import ssl
import subprocess
import sys
import threading
import time

ROOT = Path(__file__).resolve().parent
MODEL = "openai/gpt-6-luna"
LIMIT = 96
OUTPUT = 2500


class Meter(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        server = self.server
        if self.path not in ("/v1/chat/completions", "/v1/responses") or not secrets.compare_digest(
                self.headers.get("Authorization", ""), "Bearer " + server.token):
            return self.send_error(403)
        if server.calls >= LIMIT:
            return self.send_error(429)
        length = int(self.headers.get("Content-Length", 0))
        if not 0 < length <= 262144:
            return self.send_error(413)
        body = json.loads(self.rfile.read(length))
        body["model"] = MODEL
        body.pop("max_completion_tokens", None)
        responses = self.path == "/v1/responses"
        body["max_output_tokens" if responses else "max_tokens"] = OUTPUT
        if body.get("stream") and not responses:
            body["stream_options"] = {"include_usage": True}
        server.calls += 1
        upstream = http.client.HTTPSConnection("openrouter.ai", context=server.context, timeout=55)
        try:
            upstream.request("POST", "/api" + self.path, json.dumps(body), {
                "Authorization": "Bearer " + server.key, "Content-Type": "application/json"})
            reply = upstream.getresponse()
            data = reply.read(8 * 1024 * 1024)
            self.send_response(reply.status)
            self.send_header("Content-Type", reply.getheader("Content-Type", "application/json"))
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            usage = None
            chunks = (line[6:] for line in data.splitlines() if line.startswith(b"data: ")) if body.get("stream") else [data]
            for chunk in chunks:
                if chunk and chunk != b"[DONE]":
                    try:
                        obj = json.loads(chunk)
                        usage = obj.get("response", obj).get("usage") or usage
                    except (ValueError, AttributeError):
                        pass
            if usage and isinstance(usage.get("cost"), (float, int)):
                server.costs.append(usage["cost"])
            self.wfile.write(data)
        except (OSError, http.client.HTTPException):
            self.send_error(502)
        finally:
            upstream.close()


def command(package, script, *args):
    return [sys.executable, "-IB", "-c",
            "import runpy,sys; root=sys.argv.pop(1); pkg=sys.argv.pop(1); "
            "sys.path[:0]=[root,root+'/'+pkg]; sys.argv.pop(0); "
            "runpy.run_path(sys.argv[0],run_name='__main__')",
            str(ROOT), package, str(ROOT / script), *map(str, args)]


def main():
    os.environ.update(DENO_DIR=str(ROOT / "cache"), DENO_NO_UPDATE_CHECK="1",
                      PATH=str(ROOT / "halo/bin") + os.pathsep + os.environ["PATH"],
                      OPENAI_AGENTS_DISABLE_TRACING="1")
    if sys.argv[1] == "--self-test":
        for pkg, script in (("gepa", "run_gepa.py"), ("halo", "halo_report.py")):
            subprocess.run(command(pkg, script, "--self-test"), check=True)
        subprocess.run([ROOT / "goal-retention", "--list"], check=True, stdout=subprocess.DEVNULL)
        return
    directory = Path(sys.argv[1]).resolve()
    sys.path.insert(0, str(ROOT / "halo"))
    import certifi
    server = HTTPServer(("127.0.0.1", 0), Meter)
    server.context = ssl.create_default_context(cafile=certifi.where())
    server.costs = []
    server.calls = 0
    server.token = secrets.token_hex(32)
    server.key = os.environ.pop("ANNACODE_EVAL_OPENROUTER_KEY")
    threading.Thread(target=server.serve_forever, daemon=True).start()
    env = dict(os.environ, ANNACODE_EVAL_PORT=str(server.server_port),
               ANNACODE_EVAL_OPENROUTER_KEY=server.token, OPENAI_API_KEY=server.token)
    trace = directory / "halo-input.jsonl"
    traces = (ROOT / "halo-input.jsonl").read_text().splitlines()
    count = len({json.loads(line)["trace_id"] for line in traces})
    events = json.loads(sys.stdin.read())
    if events:
        sample = json.loads(traces[0])
        sample.update(trace_id=secrets.token_hex(16), span_id=secrets.token_hex(8),
                      name="chat-events", parent_span_id="")
        sample["resource"]["attributes"]["service.name"] = "AnnaCode event summary"
        sample["attributes"] = {"annacode.case": "chat-events", "openinference.span.kind": "CHAIN",
                                "input.value": json.dumps(events)}
        traces.append(json.dumps(sample))
    trace.write_text("\n".join(traces) + "\n")
    with (directory / "halo.md").open("w") as report, (directory / "halo.log").open("w") as log:
        subprocess.run(command("halo", "halo_report.py", trace), env=env, stdout=report,
                       stderr=log, check=True, timeout=240)
    analysis = (directory / "halo.md").read_text().strip()
    if not analysis:
        raise ValueError("HALO returned an empty report")
    gepa = directory / "gepa"
    with (directory / "gepa.log").open("w") as log:
        subprocess.run(command("gepa", "run_gepa.py", ROOT / "goal-retention", gepa),
                       env=env, stdout=log, stderr=subprocess.STDOUT, check=True, timeout=480)
    comparison = json.loads((gepa / "comparison.json").read_text())
    baseline = {case["id"]: case for case in comparison["seed"]}
    if not baseline or set(baseline) != {case["id"] for case in comparison["candidate"]}:
        raise ValueError("Incomplete holdout comparison")
    (directory / "report.json").write_text(json.dumps({
        "schema_version": 1, "model": MODEL, "run_id": directory.name,
        "completed_at": int(time.time()), "requests": server.calls,
        "cost_usd": sum(server.costs) if len(server.costs) == server.calls else None,
        "halo": {"synthetic_traces": count, "chat_events": len(events), "analysis": analysis},
        "gepa": {
            "seed_policy": (gepa / "seed.txt").read_text().strip(),
            "candidate_policy": (gepa / "candidate.txt").read_text().strip(),
            "cases": [
                {"id": case["id"], "expected": case["expected"],
                 "baseline": baseline[case["id"]]["answer"], "candidate": case["answer"]}
                for case in comparison["candidate"]
            ],
        },
    }) + "\n")


if __name__ == "__main__":
    main()
