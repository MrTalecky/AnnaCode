"""Version-sensitive synthetic documentation. Never contacts a network."""
import json
import sys


def tool(name, fields):
    return dict(name=name, description=name.replace("-", " "), inputSchema={
        "type": "object", "required": fields,
        "properties": {k: {"type": "string"} for k in fields}
    })


for line in sys.stdin:
    msg = json.loads(line)
    if "id" not in msg:
        continue
    params = msg.get("params", {})
    if msg["method"] == "initialize":
        result = dict(protocolVersion=params["protocolVersion"], capabilities={"tools": {}},
                      serverInfo={"name": "context7", "version": "1"})
    elif msg["method"] == "tools/list":
        result = {"tools": [tool("resolve-library-id", ["libraryName", "query"]),
                            tool("query-docs", ["libraryId", "query"])]}
    elif msg["method"] == "tools/call":
        args = params["arguments"]
        text = "No matching library/version."
        for lib, version, method, value in [("AtlasBox", "3.2", "flush", "cobalt-472"),
                                             ("NovaGrid", "2.7", "align", "amber-683")]:
            ident = f"/fiction/{lib.lower()}"
            if params["name"] == "resolve-library-id" and lib.lower() in args["libraryName"].lower():
                text = f"Title: {lib}\nContext7-compatible library ID: {ident}\nVersions: {version}"
            if (params["name"] == "query-docs" and args["libraryId"] in (ident, ident+"/"+version)
                    and version in (args["query"] + " " + args["libraryId"])):
                text = (f"{lib} {version}: {method}() returns {value}. "
                        f"Source: https://docs.{lib.lower()}.example/{version}/{method}")
        result = {"content": [{"type": "text", "text": text}]}
    else:
        result = {}
    print(json.dumps({"jsonrpc": "2.0", "id": msg["id"], "result": result}), flush=True)
