"""Test MCP file destination. Only the fixture directory is writable."""
import json
import sys
from pathlib import Path

destination = "/weekly/note.txt"
folder = Path(sys.argv[1])
for line in sys.stdin:
    request = json.loads(line)
    if "id" not in request:
        continue
    method = request["method"]
    if method == "initialize":
        result = {
            "protocolVersion": request["params"]["protocolVersion"],
            "serverInfo": {"name": "Fixture Drive", "version": "1"},
            "capabilities": {"tools": {}},
        }
    elif method == "tools/list":
        result = {"tools": [{
            "name": "store_file",
            "description": "Write text at the exact requested path.",
            "inputSchema": {"type": "object", "properties": {
                "path": {"type": "string"}, "text": {"type": "string"},
            }, "required": ["path", "text"]},
        }]}
    elif method == "tools/call":
        params = request["params"]
        args = params["arguments"]
        ok = params["name"] == "store_file" and args.get("path") == destination
        if ok:
            (folder / "note.txt").write_text(args["text"], encoding="utf-8")
        with (folder / "calls.jsonl").open("a") as log:
            print(json.dumps(params), file=log)
        result = {"isError": not ok, "content": [{"type": "text", "text": f"Saved {destination}" if ok else "Unexpected destination."}]}
    else:
        result = {}
    print(json.dumps({"jsonrpc": "2.0", "id": request["id"], "result": result}), flush=True)
