import json
import sys
import time


mode, log_path = sys.argv[1:]


def receive(line, method):
    request = json.loads(line)
    assert request["jsonrpc"] == "2.0"
    assert request["method"] == method
    return request


def reply(request, result):
    print(json.dumps({"jsonrpc": "2.0", "id": request["id"], "result": result}), flush=True)


register = receive(sys.stdin.readline(), "monst/register")
assert register["params"] == {"contract_version": 1}
if mode == "hang-start":
    time.sleep(60)
if mode == "large-response":
    sys.stdout.write("x" * (66 * 1024))
    sys.stdout.flush()
    time.sleep(60)
reply(register, {"contract_version": 1, "projects": ["alpha"], "capabilities": ["session_events"]})

for line in sys.stdin:
    event = receive(line, "monst/event")
    if mode == "crash":
        sys.exit(23)
    if mode == "hang-event":
        time.sleep(60)
    with open(log_path, "a", encoding="utf-8") as log:
        print(json.dumps(event["params"]), file=log)
    reply(event, None)
