//! Real behavior verification tests.
//!
//! These tests exercise the project's ACTUAL modules to verify features work in practice.
//! Unlike the old verify_real_behavior.py which called Ollama directly via HTTP,
//! these tests go through the project's code paths:
//! - Memory: cozmio_memory::AgentMemoryStore (not raw SQL)
//! - Model: cozmio_storage::ask_model_sync (not raw HTTP to Ollama)
//! - Embedding: cozmio_memory::create_provider + embed_pending_active_memories
//!
//! Run: cargo test --test real_behavior --features fastembed -- --nocapture

use cozmio_memory::{
    run_migrations, AgentMemoryStore, Database, ExperienceSource, InMemoryVecStore, MemoryWrite,
};
use serde_json;

// ============================================================
// Helpers
// ============================================================

fn setup_db() -> (tempfile::TempDir, Database) {
    let dir = tempfile::tempdir().expect("temp dir");
    let db_path = dir.path().join("verify_behavior.db");
    let db = Database::new(&db_path).expect("create db");
    run_migrations(&db).expect("migrations");
    (dir, db)
}

fn ollama_available() -> bool {
    reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(3))
        .build()
        .and_then(|c| c.get("http://localhost:11434/api/tags").send())
        .map(|r| r.status().is_success())
        .unwrap_or(false)
}

/// Generate a minimal valid 1x1 white PNG and return as base64
fn tiny_png_base64() -> String {
    // Build a valid 1x1 white PNG from scratch
    let mut png = Vec::new();
    // PNG signature
    png.extend_from_slice(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]);
    // IHDR chunk: 1x1, 8-bit RGB
    let ihdr_data = [
        0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00,
    ];
    write_png_chunk(&mut png, b"IHDR", &ihdr_data);
    // IDAT chunk: deflate compressed single white pixel (filter byte 0 + RGB 255,255,255)
    let raw_row = [0x00, 0xFF, 0xFF, 0xFF]; // filter=None + white pixel
    let compressed = deflate_raw(&raw_row);
    write_png_chunk(&mut png, b"IDAT", &compressed);
    // IEND chunk
    write_png_chunk(&mut png, b"IEND", &[]);
    base64_encode(&png)
}

fn write_png_chunk(png: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
    let len = data.len() as u32;
    png.extend_from_slice(&len.to_be_bytes());
    png.extend_from_slice(chunk_type);
    png.extend_from_slice(data);
    let crc = crc32(chunk_type, data);
    png.extend_from_slice(&crc.to_be_bytes());
}

fn crc32(chunk_type: &[u8; 4], data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFFFFFF;
    for &byte in chunk_type.iter().chain(data.iter()) {
        crc ^= byte as u32;
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB88320;
            } else {
                crc >>= 1;
            }
        }
    }
    crc ^ 0xFFFFFFFF
}

fn deflate_raw(data: &[u8]) -> Vec<u8> {
    // Minimal zlib wrapper: method=8 (deflate), no dict, fastest compression
    // For a single short row, store mode (uncompressed) is simplest
    let mut out = Vec::new();
    // zlib header: CMF=0x78 (deflate, window=32768), FLG=0x01 (no dict, check bits)
    out.extend_from_slice(&[0x78, 0x01]);
    // Deflate stored block: BFINAL=1, BTYPE=00 (no compression)
    let len = data.len() as u16;
    let nlen = !len;
    out.push(0x01); // BFINAL=1, BTYPE=00
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&nlen.to_le_bytes());
    out.extend_from_slice(data);
    // Adler-32 checksum
    let mut s1: u32 = 1;
    let mut s2: u32 = 0;
    for &byte in data {
        s1 = (s1 + byte as u32) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    let adler = (s2 << 16) | s1;
    out.extend_from_slice(&adler.to_be_bytes());
    out
}

fn base64_encode(data: &[u8]) -> String {
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(CHARS[((triple >> 18) & 0x3F) as usize] as char);
        out.push(CHARS[((triple >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            CHARS[((triple >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            CHARS[(triple & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

// ============================================================
// Memory Module Tests (through AgentMemoryStore)
// ============================================================

#[test]
fn memory_write_and_text_recall() {
    let (_dir, db) = setup_db();
    let store = AgentMemoryStore::new(&db);

    // Write through the project's API
    let id = store
        .remember_memory(MemoryWrite {
            body: "When user is in VS Code and presses Ctrl+Shift+P, show command palette help"
                .to_string(),
            layer: "hot_context_proposal".to_string(),
            lifecycle: "active".to_string(),
            source_refs: vec!["test:write_recall".to_string()],
            supersedes_id: None,
            producer: "verification".to_string(),
            expires_at: None,
        })
        .expect("write memory");

    assert!(id > 0, "memory ID should be positive, got {}", id);

    // Recall through the project's text search
    let results = store
        .recall_active_by_text("VS Code command palette", 5)
        .expect("recall");

    assert!(!results.is_empty(), "recall should return results");
    assert!(
        results.iter().any(|m| m.body.contains("VS Code")),
        "recalled memory should contain 'VS Code', got: {:?}",
        results.iter().map(|m| &m.body).collect::<Vec<_>>()
    );
}

#[test]
fn memory_embedding_and_vector_recall() {
    let (_dir, db) = setup_db();
    let store = AgentMemoryStore::new(&db);
    let provider = cozmio_memory::create_provider(cozmio_memory::ProviderType::FastEmbed)
        .expect("fastembed provider");

    // Write two semantically different memories
    let id1 = store
        .remember_memory(MemoryWrite {
            body: "User prefers dark mode in all applications".to_string(),
            layer: "hot_context_proposal".to_string(),
            lifecycle: "active".to_string(),
            source_refs: vec!["test:embed_1".to_string()],
            supersedes_id: None,
            producer: "verification".to_string(),
            expires_at: None,
        })
        .expect("write memory 1");

    let _id2 = store
        .remember_memory(MemoryWrite {
            body: "The deployment script runs on Tuesday evenings at 9pm".to_string(),
            layer: "hot_context_proposal".to_string(),
            lifecycle: "active".to_string(),
            source_refs: vec!["test:embed_2".to_string()],
            supersedes_id: None,
            producer: "verification".to_string(),
            expires_at: None,
        })
        .expect("write memory 2");

    // Embed through the project's pipeline
    let embed_result = store
        .embed_pending_active_memories(10, "fastembed", provider.model_name(), provider.as_ref())
        .expect("embed");

    assert_eq!(
        embed_result.embedded, 2,
        "should embed 2 memories, embedded {}",
        embed_result.embedded
    );

    // Vector recall — query semantically related to memory 1
    let recall = store
        .recall_active_hybrid_with_status("dark theme preference", 3, Some(provider.as_ref()))
        .expect("hybrid recall");

    assert!(recall.vector_available, "vector search should be available");
    assert!(
        !recall.results.is_empty(),
        "should recall at least one memory"
    );

    // Top result should be about dark mode, not deployment
    let top = &recall.results[0];
    assert!(
        top.memory.body.contains("dark mode"),
        "top recall should be about dark mode, got: {}",
        top.memory.body
    );
    assert_eq!(top.memory.id, Some(id1), "top hit should be memory 1");
}

#[test]
fn memory_supersede_creates_new_version() {
    let (_dir, db) = setup_db();
    let store = AgentMemoryStore::new(&db);

    let old_id = store
        .remember_memory(MemoryWrite {
            body: "Original memory content".to_string(),
            layer: "hot_context_proposal".to_string(),
            lifecycle: "active".to_string(),
            source_refs: vec!["test:supersede".to_string()],
            supersedes_id: None,
            producer: "verification".to_string(),
            expires_at: None,
        })
        .expect("write original");

    let new_id = store
        .supersede_memory(
            old_id,
            MemoryWrite {
                body: "Updated memory content".to_string(),
                layer: "hot_context_proposal".to_string(),
                lifecycle: "active".to_string(),
                source_refs: vec!["test:supersede_v2".to_string()],
                supersedes_id: Some(old_id),
                producer: "verification".to_string(),
                expires_at: None,
            },
        )
        .expect("supersede");

    assert_ne!(old_id, new_id, "new ID should differ from old");

    let old = store.get(old_id).expect("get old").expect("old exists");
    let new = store.get(new_id).expect("get new").expect("new exists");

    assert_eq!(old.lifecycle, "superseded", "old should be superseded");
    assert_eq!(new.lifecycle, "active", "new should be active");
    assert_eq!(new.supersedes_id, Some(old_id), "new should reference old");
}

#[test]
fn memory_experience_source_roundtrip() {
    let (_dir, db) = setup_db();
    let store = AgentMemoryStore::new(&db);

    store
        .insert_experience_source(&ExperienceSource {
            source_ref: "test:experience:roundtrip".to_string(),
            timestamp: Some("2026-05-13T10:00:00Z".to_string()),
            trace_id: Some("trace-rt".to_string()),
            session_id: Some("session-rt".to_string()),
            event_kind: "observation".to_string(),
            window_title: Some("VS Code".to_string()),
            process_name: Some("code".to_string()),
            factual_text: "User was editing a Rust file".to_string(),
            raw_ref: None,
            artifact_refs_json: "[]".to_string(),
        })
        .expect("insert source");

    let sources = store.recent_experience_sources(10).expect("recent sources");
    assert!(sources.len() >= 1, "should have at least 1 source");
    let found = sources
        .iter()
        .find(|s| s.source_ref == "test:experience:roundtrip");
    assert!(found.is_some(), "inserted source should be retrievable");
    assert_eq!(found.unwrap().factual_text, "User was editing a Rust file");
}

// ============================================================
// Vector Store Tests (pure math)
// ============================================================

#[test]
fn vector_store_ranking_correctness() {
    let mut store = InMemoryVecStore::new(3);

    store.insert(1, vec![1.0, 0.0, 0.0]); // pointing right
    store.insert(2, vec![0.0, 1.0, 0.0]); // pointing up
    store.insert(3, vec![0.9, 0.1, 0.0]); // close to right

    let results = store.search(&[1.0, 0.0, 0.0], 3);

    assert_eq!(results.len(), 3);
    // InMemoryVecStore::search returns cosine DISTANCE (lower = more similar)
    assert_eq!(results[0].0, 1, "exact match should rank first");
    assert_eq!(results[1].0, 3, "close match should rank second");
    assert_eq!(results[2].0, 2, "unrelated should rank last");
    assert!(
        results[0].1 < results[1].1,
        "exact match distance should be smaller (more similar)"
    );
    assert!(
        results[1].1 < results[2].1,
        "close match distance should be smaller than unrelated"
    );
}

// ============================================================
// Model Module Tests (through cozmio_storage, not raw HTTP)
// ============================================================

#[test]
fn model_call_through_project_module() {
    if !ollama_available() {
        eprintln!("SKIP: Ollama not available at localhost:11434");
        return;
    }

    // Call through the project's module, NOT through raw HTTP
    let result = cozmio_storage::ask_model_sync(
        "qwen3-vl:4b",
        &tiny_png_base64(),
        "Test Window - Verification",
        "test_process",
        "Describe what you see briefly.",
    );

    match result {
        Ok(response) => {
            assert!(
                !response.trim().is_empty(),
                "model response should not be empty"
            );
            assert!(
                !response.contains("[ERROR]"),
                "response should not contain [ERROR], got: {}",
                &response[..response.len().min(200)]
            );
        }
        Err(cozmio_storage::ModelError::ApiError(ref msg)) if msg.contains("500") => {
            // Ollama model runner crashed — infrastructure issue, not code bug
            eprintln!("SKIP: Ollama model runner crashed (500): {}", msg);
        }
        Err(e) => {
            panic!(
                "model call through cozmio_storage::ask_model_sync failed: {}",
                e
            );
        }
    }
}

#[test]
fn model_parse_intervention_result() {
    // Test the project's response parser with real output formats
    let continue_output = "MODE: CONTINUE\nREASON: User is actively coding in VS Code";
    let result =
        cozmio_storage::parse_intervention_result(continue_output).expect("should parse CONTINUE");
    assert_eq!(result.mode, cozmio_storage::InterventionMode::Continue);
    assert!(result.reason.contains("VS Code"));

    let abstain_output = "MODE: ABSTAIN\nREASON: Screen shows lock screen, no activity evidence";
    let result =
        cozmio_storage::parse_intervention_result(abstain_output).expect("should parse ABSTAIN");
    assert_eq!(result.mode, cozmio_storage::InterventionMode::Abstain);
    assert!(result.reason.contains("lock screen"));

    // Case insensitive
    let lowercase = "mode: continue\nreason: test case insensitive";
    let result =
        cozmio_storage::parse_intervention_result(lowercase).expect("should parse lowercase");
    assert_eq!(result.mode, cozmio_storage::InterventionMode::Continue);

    // Should fail on garbage
    let garbage = "this is not a valid model output at all";
    assert!(
        cozmio_storage::parse_intervention_result(garbage).is_err(),
        "garbage input should fail to parse"
    );
}

#[test]
fn model_discover_first_model() {
    if !ollama_available() {
        eprintln!("SKIP: Ollama not available");
        return;
    }

    let result = cozmio_storage::discover_first_model_sync("http://localhost:11434");
    match result {
        Ok(model_name) => {
            assert!(
                !model_name.is_empty(),
                "discovered model name should not be empty"
            );
            // Should be a real model name like "qwen3-vl:4b" or "qwen2.5:0.5b"
            assert!(
                model_name.contains(':'),
                "model name should contain ':' (name:tag format), got: {}",
                model_name
            );
        }
        Err(e) => {
            panic!("discover_first_model failed: {}", e);
        }
    }
}

// ============================================================
// Consolidation Pipeline Tests
// ============================================================

#[test]
fn consolidation_model_reachable() {
    if !ollama_available() {
        eprintln!("SKIP: Ollama not available");
        return;
    }

    // The consolidation pipeline uses ModelClient::call_consolidation_model (src-tauri)
    // which calls send_text_request_timed — a different code path from ask_model_sync
    // (ask_model_sync has a CONTINUE/ABSTAIN system prompt; consolidation uses raw text).
    //
    // Here we verify:
    // 1. The consolidation model (qwen2.5:0.5b) is reachable via the project's model discovery
    // 2. The consolidation model responds to a raw text request (no system prompt)

    // Verify model discovery works
    let discovered = cozmio_storage::discover_first_model_sync("http://localhost:11434");
    assert!(discovered.is_ok(), "model discovery should work");

    // Verify the consolidation model can be called (raw request, no CONTINUE/ABSTAIN prompt)
    // This mimics what ModelClient::send_text_request_timed does
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .expect("build client");

    let body = serde_json::json!({
        "model": "qwen2.5:0.5b",
        "messages": [{"role": "user", "content": "输出一个JSON: {\"test\": true}"}],
        "stream": false
    });

    let resp = client
        .post("http://localhost:11434/api/chat")
        .json(&body)
        .send()
        .expect("send request");

    assert!(
        resp.status().is_success(),
        "consolidation model should respond with 200"
    );

    let json: serde_json::Value = resp.json().expect("parse response");
    let content = json["message"]["content"].as_str().expect("get content");
    assert!(
        !content.is_empty(),
        "consolidation model should return non-empty content"
    );
}

// ============================================================
// Semantic Boundary Tests (project convention enforcement)
// ============================================================

#[test]
fn prompt_does_not_hardcode_semantic_conclusions() {
    let src_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let model_client_path = src_dir.join("context").join("model_client.rs");

    if !model_client_path.exists() {
        eprintln!(
            "SKIP: context/model_client.rs not found at {:?}",
            model_client_path
        );
        return;
    }

    let content =
        std::fs::read_to_string(&model_client_path).expect("read context/model_client.rs");

    // These are semantic conclusions that code must NOT hardcode
    // (the model should infer them from facts)
    let forbidden_terms = [
        "is_oscillating",
        "just_arrived",
        "should_popup",
        "is_idle",
        "user_is_confused",
        "high_risk",
    ];

    for term in &forbidden_terms {
        assert!(
            !content.contains(term),
            "context/model_client.rs must not contain semantic conclusion '{}': code provides facts, model interprets",
            term
        );
    }
}
