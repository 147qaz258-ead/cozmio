import json, sys, os

f = r"C:\Users\29913\AppData\Local\cozmio\recall_agent\traces\2026-05-23\01KS9RAA2GEX1KSCPSGE66QKGH.jsonl"

events = []
with open(f, "r", encoding="utf-8", errors="replace") as fh:
    for line in fh:
        line = line.strip()
        if not line:
            continue
        try:
            events.append(json.loads(line))
        except Exception as e:
            print("PARSE_FAIL:", e, line[:200])

print("total events:", len(events))
print("kinds in order:")

for i, e in enumerate(events):
    kind = e.get("event", "?")
    parts = []
    if kind == "UserMessage":
        parts.append("text=" + repr(e.get("text", ""))[:80])
    elif kind == "ModelStreamStart":
        parts.append("step=" + str(e.get("step")))
    elif kind == "ModelStreamEnd":
        parts.append("step=" + str(e.get("step")))
        parts.append("finish=" + str(e.get("finish_reason")))
        parts.append("prompt_t=" + str(e.get("prompt_tokens")))
        parts.append("comp_t=" + str(e.get("completion_tokens")))
        parts.append("resp_len=" + str(len(e.get("full_response", ""))))
    elif kind == "ToolCall":
        parts.append("tool=" + str(e.get("tool_name")))
        parts.append("args=" + json.dumps(e.get("arguments", {}), ensure_ascii=False)[:120])
    elif kind == "ToolResult":
        parts.append("tool=" + str(e.get("tool_name")))
        parts.append("ok=" + str(e.get("ok")))
        parts.append("dur=" + str(e.get("duration_ms")) + "ms")
        parts.append("err=" + str(e.get("error")))
    elif kind == "AgentResponse":
        parts.append("len=" + str(len(e.get("text", ""))))
        parts.append("no_evidence=" + str(e.get("no_evidence_warning")))
    elif kind == "Abstain":
        parts.append("reason=" + str(e.get("reason")))
    elif kind == "Error":
        parts.append("layer=" + str(e.get("layer")))
        parts.append("msg=" + str(e.get("message", ""))[:140])
    elif kind == "SessionEnd":
        parts.append("reason=" + str(e.get("end_reason")))
    print(f" [{i}] ts={e.get('ts_ms')} {kind}: {' '.join(parts)}")

# also dump first ModelStreamEnd full_response to see what model actually said
for e in events:
    if e.get("event") == "ModelStreamEnd":
        full = e.get("full_response", "")
        print("\n--- first ModelStreamEnd full_response (first 2000 chars) ---")
        print(full[:2000])
        break

# dump any Error
for e in events:
    if e.get("event") == "Error":
        print("\n--- Error event ---")
        print(json.dumps(e, ensure_ascii=False, indent=2))
