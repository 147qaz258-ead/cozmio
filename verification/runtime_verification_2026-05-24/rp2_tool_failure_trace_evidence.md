# RP-2: tool_failure trace evidence

## Source
- Bench run: `verification/bench_runs/2026-05-24T06-54-42Z/`
- 6 case traces analyzed

## All ok=false ToolResult entries

### Trace 1: time_anchor_001.jsonl (line 5)
```json
{"event":"ToolResult","ts_ms":1779605721526,"step":0,"tool_name":"list_segments","ok":false,"result":{"error":"error sending request for url (http://127.0.0.1:9877/tools/list_segments?from_ts=1779602682437&limit=10&to_ts=1779605682437)"},"error":"error sending request for url (http://127.0.0.1:9877/tools/list_segments?from_ts=1779602682437&limit=10&to_ts=1779605682437)","duration_ms":8659,"retry_count":2}
```
- tool_name: `list_segments`
- error: `error sending request for url (http://127.0.0.1:9877/tools/list_segments?...)`
- duration_ms: 8659
- retry_count: 2

### Trace 2: tool_search_001.jsonl (line 5)
```json
{"event":"ToolResult","ts_ms":1779606266070,"step":0,"tool_name":"list_segments","ok":false,"result":{"error":"error sending request for url (http://127.0.0.1:9877/tools/list_segments?from_ts=1779600154435&limit=10&to_ts=1779606154435)"},"error":"error sending request for url (http://127.0.0.1:9877/tools/list_segments?from_ts=1779600154435&limit=10&to_ts=1779606154435)","duration_ms":8625,"retry_count":2}
```
- tool_name: `list_segments`
- error: `error sending request for url (http://127.0.0.1:9877/tools/list_segments?...)`
- duration_ms: 8625
- retry_count: 2

### Trace 3: memory_lookup_001.jsonl (line 5)
```json
{"event":"ToolResult","ts_ms":1779607055587,"step":0,"tool_name":"search_ocr","ok":false,"result":{"error":"error sending request for url (http://127.0.0.1:9877/tools/search_ocr?from_ts=1773558913967&limit=10&query=Rust&to_ts=1779606913967)"},"error":"error sending request for url (http://127.0.0.1:9877/tools/search_ocr?from_ts=1773558913967&limit=10&query=Rust&to_ts=1779606913967)","duration_ms":8660,"retry_count":2}
```
- tool_name: `search_ocr`
- error: `error sending request for url (http://127.0.0.1:9877/tools/search_ocr?...)`
- duration_ms: 8660
- retry_count: 2

### Trace 4: memory_lookup_001.jsonl (line 8)
```json
{"event":"ToolResult","ts_ms":1779607154509,"step":1,"tool_name":"list_segments","ok":false,"result":{"error":"error sending request for url (http://127.0.0.1:9877/tools/list_segments?from_ts=1773558913967&to_ts=1779606913967)"},"error":"error sending request for url (http://127.0.0.1:9877/tools/list_segments?from_ts=1773558913967&to_ts=1779606913967)","duration_ms":8664,"retry_count":2}
```
- tool_name: `list_segments`
- error: `error sending request for url (http://127.0.0.1:9877/tools/list_segments?...)`
- duration_ms: 8664
- retry_count: 2

## Summary

- Total ok=false ToolResult events: **4**
- All errors identical pattern: `"error sending request for url (http://127.0.0.1:9877/tools/...)"`"
- Tools affected: `list_segments` (3), `search_ocr` (1)
- All have retry_count=2, duration_ms ~8625-8664
- Traces with NO ok=false ToolResult: out_of_range_001, abstain_001, time_anchor_002

## Diagnosis

**Root cause**: agent_query_api server was not running on port 9877 when bench executed.

The reqwest error "error sending request for url" is the connection-refused error message. The server (QueryApiServer in agent_query_api/server.rs) needs to be started by the desktop app (main.rs) before bench can use it.

**Secondary bug**: `bucket_error()` in bench.rs classifies these as "other" instead of "network" because the string "error sending request" does not contain "connection" or "network_error".

## Classification (per Step 2 table)

| Error content | Root cause | Classification |
|---|---|---|
| `error sending request for url (http://127.0.0.1:9877/...)` | agent_query_api not running | network_error (connection refused) |
