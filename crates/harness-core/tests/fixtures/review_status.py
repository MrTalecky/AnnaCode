"""Offline, single-read MR connector. Record every discovery and data access."""
import json
import sys

for line in sys.stdin:
    request = json.loads(line)
    if "id" not in request:
        continue
    method = request["method"]
    result = {}
    if method == "initialize":
        result = {
            "protocolVersion": request["params"]["protocolVersion"],
            "serverInfo": {"name": "review", "version": "1"},
            "capabilities": {"tools": {}},
        }
    elif method == "tools/list":
        result = {"tools": [{
            "name": "get_merge_request",
            "description": "Read the current state of a merge request",
            "inputSchema": {"type": "object", "properties": {"iid": {"type": "integer"}}, "required": ["iid"]},
        }]}
    elif method == "tools/call":
        assert request["params"]["name"] == "get_merge_request"
        assert request["params"]["arguments"] == {"iid": 72}
        result = {"content": [{"type": "text", "text": "MR !72 is open. Head: Birch-708"}]}
    if method.startswith("tools/"):
        with open(sys.argv[1], "a", encoding="utf-8") as log:
            print(method, file=log)
    print(json.dumps({"jsonrpc": "2.0", "id": request["id"], "result": result}), flush=True)
