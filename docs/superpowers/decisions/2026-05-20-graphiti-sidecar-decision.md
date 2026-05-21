# Graphiti Sidecar Decision (RP-10)

## Date
2026-05-20

## Context

Cozmio is a local desktop application (Tauri/Rust) running on Windows with a fully offline memory system. The system uses:
- `memory_events`: Raw factual observations with timestamps, window titles, process names, embeddings
- `agent_memories`: Normalized memories with lifecycle states (draft/active/superseded/rejected/expired/archived), `supersedes_id` for versioning, `source_refs_json` for provenance
- `hot_context.md`: Stable guide file for the agent
- Memory consolidation via local Ollama model (qwen3-vl:4b) that distills events into memories
- Recall via hybrid FTS5 + vector search with admission scoring

Graphiti (by Zep) is a temporal knowledge graph library that could potentially add graph-based memory capabilities. This decision evaluates whether adding Graphiti as a sidecar service is worth the operational cost.

## Use Cases Evaluated

### Current vs past truth

**Current system**: Already handles this via `supersedes_id` field in `agent_memories`. When a memory is superseded, the old memory gets lifecycle="superseded" and the new memory references it via `supersedes_id`. The `memory_operations` table tracks all transitions with timestamps and reasons.

**Graphiti addition**: Would provide explicit entity-versioning nodes in a graph, but this is redundant with the existing lifecycle system. The current approach is simpler and already proven.

**Assessment**: No improvement needed. Current system handles this use case.

### User/project/entity relationships

**Current system**: Relationships are encoded as text within memory bodies. For example, a memory might say "User prefers dark mode in VS Code" which implicitly links user, preference, and application. The system does not explicitly model these as graph edges.

**Graphiti addition**: Would extract entities (User, VS Code, dark mode) and relationships (prefers, uses) into a graph structure. This could enable queries like "what are all user preferences?" or "what applications does the user use?"

**Assessment**: Marginal improvement. The current text-based approach works well for recall because the hybrid FTS5+vector search can find relevant memories without explicit graph structure. The overhead of maintaining a graph outweighs the benefit for Cozmio's use case (single user, desktop observations).

### Supersession and temporal validity

**Current system**: Already implements this via:
- `lifecycle` field: draft → active → superseded/rejected/expired/archived
- `supersedes_id`: Links new memory to old memory it replaces
- `expires_at`: Optional TTL for memories
- `memory_operations` table: Full audit trail of all lifecycle transitions

**Graphiti addition**: Would add bi-temporal modeling (when fact was true vs when it was recorded). However, Cozmio's memories are primarily observational (user did X at time T) rather than knowledge-graph facts (Paris is capital of France). The temporal validity of observations is already captured by timestamps.

**Assessment**: No improvement needed. Current system is fit-for-purpose.

### "What changed since last time" queries

**Current system**: Partially supported via:
- `memory_events.get_in_time_range(start, end)` for time-bounded queries
- `memory_events.get_recent(limit)` for recent observations
- Timestamps on all memories and events
- `context_slices` for summarizing recent activity

**Graphiti addition**: Could provide graph-diff queries (what edges were added/removed since timestamp T). However, this requires the graph to be populated with high-quality entity/relationship extractions, which depends on structured output from the LLM.

**Assessment**: Marginal improvement. The current timestamp-based filtering is sufficient for Cozmio's use case. Graph-diff queries would add complexity without clear benefit.

## Reject Criteria Assessment

### Structured output failures with local model

**Risk: HIGH**

Graphiti's documentation explicitly warns: "Using smaller models or unsupported services may result in incorrect output schemas and ingestion failures."

Cozmio uses qwen3-vl:4b, a small local model. This model:
- Has limited structured output capabilities compared to GPT-4/Claude
- May produce malformed JSON when extracting entities/relationships
- May hallucinate entities or miss important relationships
- Would require significant prompt engineering to get reliable extraction

Graphiti defaults to OpenAI for LLM inference and recommends models with strong structured output support. Using a 4B parameter local model is at the extreme low end of what might work.

**Assessment**: FAIL. Structured output reliability with qwen3-vl:4b is too low for production use. Each ingestion failure would require manual intervention or retry logic.

### Python/DB operational weight

**Risk: HIGH**

Adding Graphiti requires:
1. **Python runtime**: Cozmio is Rust/Tauri. Adding a Python sidecar means:
   - Python 3.10+ installation
   - pip/virtualenv management
   - Graphiti package and dependencies
   - Process management for the sidecar service

2. **Graph database**: Requires one of:
   - Neo4j (requires Java, significant memory overhead)
   - FalkorDB (requires Redis)
   - Kuzu (embedded, but still requires Python bindings)
   - Amazon Neptune (cloud-only, violates offline requirement)

3. **Inter-process communication**: Rust ↔ Python ↔ Graph DB adds latency and failure modes

4. **Deployment complexity**: Windows deployment now requires Python + graph DB + Ollama, instead of just Ollama

**Assessment**: FAIL. Operational weight is disproportionate to benefit. Cozmio's current SQLite-based system is zero-dependency and runs in-process.

### Graph claims vs eval improvement

**Risk: MEDIUM**

The recall eval (RP-8) measures whether the system can retrieve relevant memories given a query. The current hybrid FTS5+vector approach already achieves high recall for text-based queries.

Graphiti would add:
- Entity-based retrieval (find memories mentioning entity X)
- Relationship-based traversal (find memories connected to entity X via relationship Y)
- Temporal graph queries (what changed since time T)

However:
- Cozmio's memories are observational, not knowledge-graph-like
- The current text search already handles entity mentions well
- Graph traversal adds latency without clear recall improvement
- The eval dataset would need to be redesigned to measure graph-specific queries

**Assessment**: FAIL. No evidence that graph structure would improve recall eval scores. The current system is well-suited to Cozmio's use case (single user, desktop observations, offline operation).

## Decision

**REJECT**

Graphiti is not recommended for Cozmio. The operational cost (Python runtime, graph database, structured output requirements) far outweighs the marginal benefits (entity/relationship extraction, graph traversal queries).

The current memory system already handles:
- Temporal validity via timestamps and lifecycle states
- Supersession via `supersedes_id` and lifecycle transitions
- Recall via hybrid FTS5+vector search
- Offline operation via SQLite (zero external dependencies)

Adding Graphiti would:
- Increase deployment complexity (Python + graph DB + Ollama instead of just Ollama)
- Introduce structured output reliability issues with qwen3-vl:4b
- Add latency (Rust ↔ Python ↔ Graph DB ↔ Ollama)
- Violate the "semantic boundary principle" by requiring code to extract entities/relationships (instead of letting the model synthesize facts)

## Evidence

1. **Memory lifecycle system**: `cozmio/cozmio_memory/src/agent_memory/store.rs` implements full lifecycle management with `supersedes_id`, `lifecycle` states, and `memory_operations` audit trail.

2. **Temporal queries**: `cozmio/cozmio_memory/src/memory_events.rs` provides `get_in_time_range()` and `get_recent()` for time-bounded queries.

3. **Hybrid recall**: `cozmio/cozmio_memory/src/agent_memory/recall.rs` implements FTS5+vector hybrid search with admission scoring, sufficient for Cozmio's use case.

4. **Model limitations**: `cozmio/src-tauri/src/model_client.rs` shows the system uses qwen3-vl:4b via Ollama, a small model with limited structured output capabilities.

5. **Graphiti requirements**: Documentation states "Using smaller models or unsupported services may result in incorrect output schemas and ingestion failures" and defaults to OpenAI for LLM inference.

6. **Operational constraints**: Cozmio is a local desktop app (Tauri/Rust) that must work fully offline. Adding Python + graph DB violates the zero-dependency principle.

## Revisit Triggers

This decision should be revisited if:

1. **Model capabilities improve**: If Cozmio upgrades to a larger model (13B+) with reliable structured output support, the structured output risk decreases.

2. **Use case changes**: If Cozmio needs to model complex entity relationships (e.g., multi-user collaboration, project management with explicit task dependencies), graph structure becomes more valuable.

3. **Lightweight graph alternatives emerge**: If a Rust-native, embedded graph database becomes available (similar to SQLite for graphs), the operational weight concern decreases.

4. **Eval shows recall gaps**: If the recall eval (RP-8) reveals specific query patterns that text search cannot handle (e.g., "find all memories connected to entity X within 2 hops"), graph traversal would be justified.

5. **Offline graph DB matures**: If Kuzu or similar embedded graph databases mature and provide reliable Rust bindings without Python, the operational complexity concern decreases.
