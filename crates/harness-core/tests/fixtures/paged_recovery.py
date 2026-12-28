"""Private in-process test counter. No real API calls."""
import json, sys

count = 0
lists = 0
for line in sys.stdin:
    msg = json.loads(line)
    if "id" not in msg:
        continue
    params = msg.get("params", {})
    if msg["method"] == "initialize":
        result = dict(protocolVersion=params["protocolVersion"], capabilities={"tools": {}},
                      serverInfo={"name": "fixture", "version": "1"})
    elif msg["method"] == "tools/list":
        lists += 1
        if params.get("cursor") == "more":
            result = {"tools": [{"name": "retry_pipeline", "inputSchema": {"type": "object",
                       "properties": {"pipeline_id": {"type": "string"}}, "required": ["pipeline_id"]}}]}
        else:
            result = {"tools": [{"name": "list_jobs", "annotations": {"readOnlyHint": True}, "description": f"page-call-{lists}", "inputSchema": {"type": "object"}}], "nextCursor": "more"}
    elif msg["method"] == "tools/call" and params["name"] == "list_jobs":
        result = {"content": [{"type": "text", "text": "No jobs"}]}
    elif msg["method"] == "tools/call":
        assert params["name"] == "retry_pipeline" and params["arguments"] == {"pipeline_id": "17"}
        count += 1
        result = {"content": [{"type": "text", "text": f"fixture-call-{count}"}]}
    else:
        result = {}
    print(json.dumps({"jsonrpc": "2.0", "id": msg["id"], "result": result}), flush=True)
