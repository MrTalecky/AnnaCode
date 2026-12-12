"""Run from an unpacked runtime with python/bin/python3.12 -IB <path to this script>."""
import http.client
import json
import os
from pathlib import Path
import runpy
import sys
import tempfile


class Fixture:
    status = 200

    def __init__(self, host, **kwargs):
        assert host == "openrouter.ai"

    def request(self, method, path, body, headers):
        assert headers["Authorization"] == "Bearer offline"
        self.body = json.loads(body)
        assert self.body["model"] == "openai/gpt-6-luna"
        assert self.body.get("max_tokens",self.body.get("max_output_tokens")) == 2500

    def getresponse(self):
        return self

    def getheader(self, name, default):
        return "text/event-stream" if self.body.get("stream") else default

    def close(self):
        pass

    def read(self, size):
        if "input" in self.body:
            call = dict(type="function_call", id="fc_1", call_id="call_1", name="final_answer",
                        arguments='{"answer":"Fixture analysis"}', status="completed")
            response = dict(id="resp_1", object="response", created_at=123456789, model=self.body["model"],
                            output=[call], status="completed", parallel_tool_calls=False, tools=[],
                            tool_choice="auto", usage=dict(input_tokens=10, output_tokens=10, total_tokens=20, cost=.001,
                            input_tokens_details=dict(cached_tokens=0),output_tokens_details=dict(reasoning_tokens=0)))
            if not self.body.get("stream"):
                return json.dumps(response).encode()
            events = [dict(type="response.created", response=dict(response,output=[],status="in_progress")),
                      dict(type="response.output_item.added",output_index=0,item=call),
                      dict(type="response.output_item.done",output_index=0,item=call),
                      dict(type="response.completed",response=response)]
            return "".join("event: "+event["type"]+"\ndata: "+json.dumps(dict(event,sequence_number=i))+"\n\n"
                           for i,event in enumerate(events)).encode()
        tools = [t["function"]["name"] for t in self.body.get("tools", [])]
        msg = {"role": "assistant", "content": '{"revision":"B","criterion":"ci","status":"open","next":"lookup_pipeline"}'}
        finish = "stop"
        if "final_answer" in tools:
            finish = "tool_calls"
            msg = {"role": "assistant", "tool_calls": [{"id": "call1", "type": "function",
                   "function": {"name": "final_answer", "arguments": '{"answer":"Fixture analysis"}'}}]}
        elif not self.body.get("stream"):
            msg["content"] = "```\nCheck the requested revision separately.\n```"
        usage = {"prompt_tokens": 10, "completion_tokens": 10, "total_tokens": 20, "cost": 0.001}
        base = {"id": "chatcmpl-fixture", "created": 123456789, "model": self.body["model"]}
        if not self.body.get("stream"):
            return json.dumps(dict(base, object="chat.completion", usage=usage, choices=[
                dict(index=0, message=msg, finish_reason=finish)])).encode()
        if "tool_calls" in msg:
            msg["tool_calls"][0]["index"] = 0
        chunks = [dict(base, object="chat.completion.chunk", choices=[
            dict(index=0, delta=msg, finish_reason=None)]), dict(base, object="chat.completion.chunk",
            choices=[dict(index=0, delta={}, finish_reason=finish)], usage=usage)]
        return ("".join("data: "+json.dumps(c)+"\n\n" for c in chunks)+"data: [DONE]\n\n").encode()


http.client.HTTPSConnection = Fixture
os.environ["ANNACODE_EVAL_OPENROUTER_KEY"] = "offline"
with tempfile.TemporaryDirectory() as output:
    root = Path(output)
    sys.argv = ["desktop_run.py", output]
    import io
    sys.stdin = io.StringIO('["check_failed","ci_unverified"]')
    try:
        runpy.run_path("desktop_run.py", run_name="__main__")
    except Exception:
        for record in root.glob("gepa/*/*.jsonl"):
            print(record.name, json.loads(record.read_text()).get("error"))
        for path in root.glob("*.log"):
            print(path.read_text()[-1400:])
        raise
    report = json.loads((root / "report.json").read_text())
    assert report["halo"]["chat_events"] == 2 and "Fixture analysis" in report["halo"]["analysis"]
    assert len(report["gepa"]["cases"]) == 9
    assert 18 < report["requests"] <= 96 and abs(report["requests"]*.001-report["cost_usd"]) < .00001
    print("Offline end-to-end passed", report["requests"], "mock requests")
