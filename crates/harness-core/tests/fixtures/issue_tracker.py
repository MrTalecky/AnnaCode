"""One local, read-only YouTrack fixture. No credentials or external I/O."""
import json
import sys

native = "--native-schema" in sys.argv
read, field, find = ("issue_details", "issueId", "issues_search") if native else ("get_issue", "issue", "search_issues")
options = {"briefOutput": {"type":"boolean"}, "saveToFile":{"type":"boolean"}} if native else {}

for line in sys.stdin:
    request = json.loads(line)
    if "id" not in request:
        continue
    method = request["method"]
    result = {}
    if method == "initialize":
        result = {
            "protocolVersion": request["params"]["protocolVersion"],
            "serverInfo": {"name": "youtrack", "version": "1"},
            "capabilities": {"tools": {}},
        }
    elif method == "tools/list":
        result = {"tools": [{
            "name": read,
            "description": "Read an issue by its readable key, for example DEV-123.",
            "inputSchema": {"type": "object", "properties": {field: {"type": "string"}, **options}, "required": [field]},
        }, {
            "name": find, "description": "Search release issues using the release version.",
            "inputSchema": {"type":"object","properties":{"query":{"type":"string"}},"required":[] if native else ["query"]},
        }]}
    elif method == "tools/call":
        params = request["params"]
        rows = [{"idReadable":"QA-21","summary":"Проверка релиза 21.0.0","description":"Код проверки релиза — Orion-719"},
                {"idReadable":"QA-22","summary":"21.0.0 RC1 регресс Cedar-816"},
                {"idReadable":"QA-23","summary":"20.0.0 старый релиз Amber-517"}]
        item = next((r for r in rows if r["idReadable"] == params["arguments"].get(field)), None)
        search = params["name"] == find and "21.0.0" in params["arguments"].get("query", "")
        ok = search or (params["name"] == read and item is not None)
        payload = {"items": rows} if search else {"issue": item}
        result = {"isError": not ok, "content": [{"type": "text", "text":
            json.dumps({"success": True, "payload": payload}, ensure_ascii=False) if ok else "Invalid issue key"}]}
    print(json.dumps({"jsonrpc": "2.0", "id": request["id"], "result": result}), flush=True)
