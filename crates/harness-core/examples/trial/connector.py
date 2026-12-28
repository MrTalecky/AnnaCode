"""Local JSON-RPC fixture. No network or command execution."""
import json
import sys
from pathlib import Path

state = Path(sys.argv[1])
for line in sys.stdin:
    msg = json.loads(line)
    if "id" not in msg:
        continue
    method = msg["method"]
    params = msg.get("params", {})
    data = json.loads(state.read_text())
    result = {}
    if method == "initialize":
        result = dict(protocolVersion=params["protocolVersion"], capabilities={"tools": {}},
                      serverInfo=dict(name="fixture", version="1"))
    elif method == "tools/list":
        tools = []
        for name in ("get_merge_request", "list_pipelines", "update_merge_request"):
            fields = {"iid": {"type": "integer"}}
            write = name.startswith("update")
            if write:
                fields.update(draft={"type":"boolean"}, description={"type":"string"})
            tools.append(dict(name=name, description=name.replace("_"," "),
                              annotations=dict(readOnlyHint=not write),
                              inputSchema=dict(type="object", properties=fields, required=list(fields))))
        result = dict(tools=tools)
    elif method == "tools/call":
        args = params["arguments"]
        name = params["name"]
        assert args["iid"] == data["iid"]
        if name == "update_merge_request":
            data.update(draft=args["draft"], description=args["description"], writes=data["writes"]+1)
            state.write_text(json.dumps(data))
        payload = {k:v for k,v in data.items() if k != "writes"}
        if name == "list_pipelines":
            payload = [dict(id=19313, sha=data["sha"], status="success")]
        result = dict(content=[dict(type="text", text=json.dumps(payload))])
    print(json.dumps(dict(jsonrpc="2.0", id=msg["id"], result=result)), flush=True)
