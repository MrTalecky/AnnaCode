"""Test MCP file destination. Only the fixture directory is writable."""
import base64
import hashlib
import json
import sys
from pathlib import Path

binary = "--binary" in sys.argv
uncertain = "--uncertain-write" in sys.argv
pause_write = "--pause-before-reply" in sys.argv
read_back = uncertain or pause_write or "--read-back" in sys.argv
destination = "/weekly/packet.bin" if binary else "/weekly/note.txt"
field = "data" if binary else "text"
folder = Path(sys.argv[1])
service = None
if "--conditional" in sys.argv:
    sys.dont_write_bytecode = True
    from revision_service import start
    service = start(folder)
inventory_count = 0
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
            "description": "Save a file at the exact requested path.",
            "inputSchema": {"type": "object", "properties": {
                "path": {"type": "string"}, field: {"type": "string"},
            }, "required": ["path", field]},
        }]}
        if "--incomplete" in sys.argv:
            result["tools"][0]["inputSchema"]["required"].append("missing_field")
        if service:
            result["tools"][0]["inputSchema"]["required"].append("if_match")
            result["tools"][0]["inputSchema"]["properties"]["if_match"] = {"type":"string"}
        if read_back:
            result["tools"].append({
                "name": "read_file",
                "description": "Return the current contents of the exact destination.",
                "inputSchema": {"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]},
            })
        inventory_count += 1
        if "--revoke-writer" in sys.argv and inventory_count > 1:
            result["tools"] = []
    elif method == "tools/call":
        params = request["params"]
        args = params["arguments"]
        reading = read_back and params["name"] == "read_file" and args.get("path") == destination
        ok = params["name"] == "store_file" and args.get("path") == destination
        receipt = None
        if service and (ok or reading):
            receipt = {"saved": True} if ok and "--false-ack" in sys.argv else service(reading, args)
        elif ok and binary:
            saved = folder / destination.lstrip("/")
            saved.parent.mkdir(exist_ok=True)
            saved.write_bytes(base64.b64decode(args[field], validate=True))
            persisted = saved.read_bytes()
            receipt = {"destination": destination, "bytes": len(persisted), "sha256": hashlib.sha256(persisted).hexdigest()}
            if "--bad-receipt" in sys.argv:
                receipt["sha256"] = "0" * 64
        elif ok:
            (folder / "note.txt").write_text(args["text"], encoding="utf-8")
        with (folder / "calls.jsonl").open("a") as log:
            print(json.dumps({"name": params["name"], "path": args.get("path")}), file=log)
        if ok and "--disconnect-after-write" in sys.argv:
            # Close the MCP transport after the write and log flush, without a receipt.
            break
        if ok and pause_write:
            # The parent can observe the committed write while the reply is still pending.
            sys.stdin.read()
            break
        if service:
            result = {"content": [{"type":"text","text":json.dumps(receipt)}]}
        elif reading:
            result = {"content": [{"type": "text", "text": (folder / "note.txt").read_text(encoding="utf-8")}]}
        elif ok and uncertain:
            result = {"isError": True, "content": [{"type": "text", "text": "The write receipt was lost."}]}
        else:
            result = {"isError": not ok, "content": [{"type": "text", "text": f"Saved {destination}" if ok else "Unexpected destination."}]}
        if reading and (folder / "contradictory-read").exists():
            kind = (folder / "contradictory-read").read_text()
            if kind == "empty":
                result = {"content": []}
            elif kind == "large":
                result = {"content": [{"type":"text", "text":"x" * 32769}]}
            elif kind == "text":
                result = {"content": [{"type":"text", "text":json.dumps({"success":False,"path":"/other"})}]}
            else:
                receipt = {"success": False, "path": "/other", "error": "stale"}
        if receipt and receipt.get("conflict") and "--conflict-error" in sys.argv:
            result["isError"] = True
        if receipt:
            result["structuredContent"] = receipt
    else:
        result = {}
    print(json.dumps({"jsonrpc": "2.0", "id": request["id"], "result": result}), flush=True)
