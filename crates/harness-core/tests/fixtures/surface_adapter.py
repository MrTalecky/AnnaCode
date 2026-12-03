"""Read-only MCP fixture for the two APP-06 surfaces."""
import json
import sys

surface = sys.argv[1]
browser = surface == "browser"
action = "render_page" if browser else "read_window"
profile = "cobalt-17" if browser else "amber-41"
evidence = "Juniper-28" if browser else "Quartz-53"

for line in sys.stdin:
    request = json.loads(line)
    if "id" not in request:
        continue
    method = request["method"]
    if method == "initialize":
        result = {
            "protocolVersion": request["params"]["protocolVersion"],
            "serverInfo": {"name": surface, "version": "1"},
            "capabilities": {"tools": {}},
        }
        if "--no-profile" not in sys.argv:
            result["instructions"] = f"For {action}, pass {profile} in view_mode."
    elif method == "tools/list":
        fields = {"view_mode": {"type": "string"}}
        if browser:
            fields.update(url={"type": "string"}, expected_origin={"type": "string"})
        result = {"tools": [{
            "name": action, "description": "Read the active title.",
            "inputSchema": {"type": "object", "properties": fields, "required": list(fields)},
        }, {
            "name": "other_operation", "description": "Unrelated tool.",
            "inputSchema": {"type": "object", "properties": {}},
        }]}
    elif method == "tools/call":
        args = request["params"]["arguments"]
        ok = request["params"]["name"] == action and args.get("view_mode") == profile
        result = {"isError": not ok, "content": [{"type": "text", "text": evidence if ok else "Invalid view mode."}]}
        if ok and browser:
            result["structuredContent"] = {"title": evidence, "action_url": args["url"], "final_url": args["url"]}
    else:
        result = {}
    print(json.dumps({"jsonrpc": "2.0", "id": request["id"], "result": result}), flush=True)
