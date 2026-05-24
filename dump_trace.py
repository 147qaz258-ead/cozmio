import json, sys, os

base = r"D:\C_Projects\Agent\cozmio\verification\bench_runs\2026-05-23T10-31-06Z\traces"

for fname in ["time_anchor_001.jsonl", "time_anchor_002.jsonl", "tool_search_001.jsonl"]:
    p = os.path.join(base, fname)
    print(f"\n{'='*70}\n{fname}\n{'='*70}")
    with open(p, "r", encoding="utf-8", errors="replace") as f:
        events = [json.loads(l) for l in f if l.strip()]
    for i, e in enumerate(events):
        kind = e.get("event")
        print(f"\n--- [{i}] {kind} ---")
        if kind == "UserMessage":
            print(repr(e.get("text", ""))[:200])
        elif kind == "ModelStreamEnd":
            full = e.get("full_response", "")
            print(f"step={e.get('step')} finish={e.get('finish_reason')} tokens={e.get('completion_tokens')}")
            print("--- FULL RESPONSE ---")
            print(full)
            print("--- END ---")
        elif kind == "ToolCall":
            print(f"tool={e.get('tool_name')} args={e.get('arguments')}")
        elif kind == "ToolResult":
            print(f"tool={e.get('tool_name')} ok={e.get('ok')}")
            r = e.get("result", {})
            if isinstance(r, dict):
                short = {k: (v if not isinstance(v, list) or len(v) < 5 else f"<list len={len(v)}>") for k, v in r.items()}
                print(f"result={short}")
        elif kind == "AgentResponse":
            print(f"len={len(e.get('text', ''))} no_evidence={e.get('no_evidence_warning')} refs={e.get('evidence_refs')}")
            print("--- TEXT ---")
            print(e.get("text", "")[:2000])
            print("--- END TEXT ---")
        elif kind == "Error":
            print(f"layer={e.get('layer')} msg={e.get('message')}")
        elif kind == "SessionEnd":
            print(f"reason={e.get('end_reason')}")
