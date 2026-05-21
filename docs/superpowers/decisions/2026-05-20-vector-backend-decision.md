# Vector Backend Decision (RP-9)

## Date

2026-05-20

## Context

Cozmio's memory system (`cozmio_memory`) uses SQLite + FTS5 for keyword search and
fastembed (v5, 384-dim ONNX) for vector embeddings. Vector search has two paths:
`sqlite-vec` (feature-gated, native SQLite virtual table) and `InMemoryVecStore`
(brute-force cosine distance over all stored embeddings loaded into RAM). The hybrid
search engine merges FTS5 BM25 results with vector cosine-similarity results, deduplicates
by event_id, and applies metadata filters (thread_id, time_range).

RP-8 eval: 50 fixture cases, all metrics pass (admission_precision=1.0,
required_ref_recall=1.0, forbidden=0, abstention_correctness=1.0). The eval status
is `needs_real_runtime_cases` because `runtime_labeled_case_count=0` -- fixture-only
metrics cannot support a 98% product claim.

The lightweight open-source adoption decision (2026-05-20) already established:
"Do not add heavy dependencies unless RP-8 real runtime eval proves the local
implementation is the bottleneck." This decision record formalizes that position
against the specific vector backend alternatives.

## Options Evaluated

### Option 1: Stay with SQLite/FTS/fastembed

**Architecture:**

- `search.rs`: `SearchEngine` performs FTS5 keyword search (BM25 ranking) and
  optional vector search, merging results.
- `embed_fastreembed.rs`: `FastEmbedProvider` wraps `fastembed::TextEmbedding`
  (default model, 384-dim). Feature-gated behind `fastembed` cargo feature.
- `vec_store.rs`: `InMemoryVecStore` brute-force cosine distance fallback when
  `sqlite-vec` feature is not enabled.
- `schema.rs`: FTS5 virtual table (`memory_events_fts`) with auto-sync trigger;
  sqlite-vec virtual table (`memory_events_vec`) when `vec` feature enabled.
- Embeddings stored as `BLOB` in `memory_events` table; decoded via
  `decode_embedding_blob()` (4-byte LE f32 chunks).

**Pros:**

- Zero additional infrastructure. SQLite is bundled via `rusqlite = { features = ["bundled"] }`.
- Native Windows support. rusqlite + bundled SQLite compiles cleanly on Windows.
- Fully offline. No network, no Docker, no external process.
- Already proven: RP-8 fixture eval passes all metrics.
- Metadata filtering uses existing SQL WHERE clauses (thread_id, timestamp range).
- Traceability: all data in one SQLite file; provenance fields (evidence_source,
  source, raw_ref) are first-class columns.
- Semantic boundary preserved: code stores factual embeddings and returns
  mechanical scores. No code-side semantic classification.
- Operational simplicity: single file database, no service management.
- Feature flags (`fastembed`, `vec`) allow progressive capability without breaking
  the build.

**Cons:**

- Brute-force vector search (InMemoryVecStore) loads all embeddings into memory.
  At current scale (~240 events) this is negligible; at 10K+ events it would
  become slow.
- sqlite-vec is alpha (0.1.10-alpha.3); the virtual table creation is
  feature-gated and the `MATCH` syntax may change.
- No native hybrid scoring (RRF or learned fusion); results are merged by
  dedup-then-sort.
- fastembed model is fixed to the default (384-dim); no built-in model
  selection or fine-tuning path.

**Evidence:**

- `cozmio/cozmio_memory/Cargo.toml`: dependencies are `rusqlite 0.32 (bundled)`,
  `sqlite-vec 0.1.10-alpha.3 (optional)`, `fastembed 5 (optional)`.
- `cozmio/cozmio_memory/src/search.rs:188-238`: hybrid search merges FTS5 +
  vector results with dedup and score-based sort.
- `cozmio/cozmio_memory/src/search.rs:300-448`: vector search uses sqlite-vec
  when `feature="vec"`, otherwise InMemoryVecStore brute-force fallback.
- `cozmio/cozmio_memory/src/vec_store.rs:33-45`: `InMemoryVecStore::search()`
  computes cosine distance for every stored vector.
- `cozmio/cozmio_memory/src/schema.rs:294-323`: FTS5 virtual table + trigger;
  sqlite-vec virtual table conditionally created.
- RP-8 eval: 50 cases, all metrics 1.0, status `needs_real_runtime_cases`.

### Option 2: Adopt Qdrant

**Architecture:**

Qdrant is a standalone vector database server written in Rust. It runs as a
separate process and communicates via gRPC (port 6334) or REST (port 6333).
The Rust client (`qdrant-client` crate) uses tonic/gRPC.

**Pros:**

- Purpose-built for vector search with HNSW indexing (sub-millisecond queries
  at any realistic scale).
- Native hybrid dense+sparse search with Reciprocal Rank Fusion.
- Rich payload filtering on arbitrary metadata fields.
- Strong traceability: collections, points, payloads, versioning.

**Cons:**

- **Windows support is limited/community-driven.** The Qdrant server officially
  targets Linux and macOS. Windows users are directed to Docker Desktop or WSL2.
  Native Windows builds may hit jemalloc/mmap issues.
- **Requires a separate service.** Qdrant is a server process, not an embedded
  library. For Cozmio (a local desktop app), this means managing a background
  service, port allocation, health checks, and crash recovery.
- **Rust client requires protoc.** The `qdrant-client` crate depends on
  tonic/gRPC, which needs protobuf compiler in PATH. This adds build complexity
  on Windows.
- **Operational overhead.** Docker Desktop is a 500MB+ dependency. WSL2 requires
  Windows Pro or enabling developer mode. Neither is acceptable for a lightweight
  desktop app.
- **Offline support requires local server.** While Qdrant can run locally, it
  is not "offline by default" -- the server must be running.
- **Violates lightweight principle.** The 2026-05-20 adoption decision
  explicitly lists Qdrant as "do not integrate now."

**Evidence:**

- Qdrant GitHub: Windows issues are community-reported; official CI tests
  Linux/macOS.
- `qdrant-client` crate: gRPC-based, requires protoc.
- Cozmio runs on Windows via Tauri; adding Docker/WSL2 as a runtime dependency
  is unacceptable for the target user experience.

### Option 3: Adopt LanceDB

**Architecture:**

LanceDB is an embedded vector database written in Rust. It stores data in the
Lance columnar format (`.lance` files on disk). No server process required --
it runs in-process, similar to SQLite. The Rust SDK (`lancedb` crate) provides
vector search, full-text search, and filtered queries.

**Pros:**

- Embedded (no server process). Closest architectural fit to Cozmio's
  single-process Tauri app.
- Rust core with native Rust SDK.
- Supports hybrid search (vector + full-text) and metadata filtering.
- Offline by design (file-based storage).
- HNSW indexing for vector search (better than brute-force at scale).

**Cons:**

- **Alpha-stage Rust SDK.** The `lancedb` Rust crate is early-stage. API
  stability is not guaranteed. Breaking changes between minor versions are
  likely.
- **New storage format.** Adopting LanceDB means introducing `.lance` files
  alongside the existing SQLite database. This doubles the storage surface
  and complicates backup/migration.
- **Build complexity.** LanceDB's Rust crate has significant native
  dependencies (Arrow, DataFusion). Build times and binary size would increase
  substantially. Windows compilation may hit additional issues.
- **No proven track record with Tauri.** While theoretically compatible (Rust
  library), LanceDB has not been widely tested in Tauri desktop apps on
  Windows.
- **Operational migration cost.** All existing memory data (240 events,
  29 context_slices, agent_memories, decision_memory, skill_memory,
  memory_operations, consolidation_runs, experience_sources, etc.) would need
  migration or dual-write logic.
- **Violates lightweight principle.** The 2026-05-20 adoption decision
  explicitly lists LanceDB as "do not integrate now."
- **Semantic boundary risk.** LanceDB's query model encourages richer
  metadata modeling. Without discipline, this could leak semantic labels
  into the storage layer.

**Evidence:**

- `lancedb` crate on crates.io: early-stage, API not stable.
- Lance columnar format: new dependency, not SQLite-compatible.
- Cozmio's schema (schema.rs) has 10+ tables in SQLite; migrating to
  LanceDB would be a major rewrite with no measurable benefit at current
  scale.

## Decision

**DECISION: Stay with SQLite/FTS/fastembed.**

The current backend is sufficient for Cozmio's requirements. RP-8 fixture eval
passes all metrics. No measurable performance or quality bottleneck exists at
the current data scale (~240 events, ~30 context_slices). The operational cost
of adopting Qdrant or LanceDB is unacceptable for a local desktop application
on Windows.

This decision aligns with the 2026-05-20 lightweight open-source adoption
principle: "Borrow the mechanism first. Add the dependency only after eval
proves the current local implementation is the bottleneck."

## Evidence Summary

1. **Current stack works.** `SearchEngine` (search.rs:188-238) performs hybrid
   FTS5 + vector search with metadata filtering. RP-8 eval: 50 cases, all
   metrics 1.0.

2. **Scale is manageable.** InMemoryVecStore brute-force search over 240
   embeddings (384-dim, ~370KB) completes in microseconds. sqlite-vec provides
   native indexed search when enabled.

3. **Qdrant requires a server.** Not embedded. Windows support is
   Docker/WSL2-dependent. Rust client needs protoc. Unacceptable for a local
   desktop app.

4. **LanceDB is alpha.** Rust SDK is early-stage. Introduces a new storage
   format alongside SQLite. Build complexity (Arrow/DataFusion) is high.
   No Tauri+Windows track record.

5. **Semantic boundary preserved.** SQLite stores embeddings as BLOBs and
   returns mechanical cosine scores. No code-side semantic classification.
   Qdrant/LanceDB payload models could tempt semantic leakage.

6. **Feature-flag progressive capability.** `fastembed` and `sqlite-vec` are
   optional features. The system degrades gracefully: no fastembed -> FTS-only;
   no sqlite-vec -> InMemoryVecStore brute-force.

## Switch Triggers

Revisit this decision if ANY of the following occur:

1. **RP-8 runtime eval proves retrieval quality is blocked.** If 50+
   `runtime_human_labeled` cases show that FTS5+fastembed cannot retrieve
   relevant memories that a vector DB could, and the failure is attributable
   to the backend (not the embedding model or prompt), then evaluate LanceDB
   as the embedded option.

2. **Data scale exceeds 10,000 events.** If memory_events grows beyond 10K
   rows and InMemoryVecStore brute-force search shows measurable latency
   (>100ms per query), and sqlite-vec is insufficient, then evaluate LanceDB.

3. **Hybrid search quality needs learned fusion.** If RP-8 eval shows that
   simple merge+dedup is worse than RRF or learned fusion, and this is the
   bottleneck, then evaluate Qdrant's native hybrid search (accepting the
   server dependency).

4. **LanceDB Rust SDK reaches stable release.** If `lancedb` crate reaches
   1.0 with documented Windows+Tauri compatibility and stable API, it becomes
   a viable embedded alternative worth re-evaluating.

5. **User explicitly requests.** If the user decides the operational cost is
   acceptable and wants to explore a vector DB for other reasons (e.g.,
   multi-device sync, larger dataset, research exploration).

Until any of these triggers fire, implementation effort should focus on:
- Growing RP-8 with real runtime labeled cases
- Improving route trace visibility
- Memory-as-file protocol refinement
- Embedding model quality (not backend infrastructure)
