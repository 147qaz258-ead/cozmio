//! Consumption ledger for the Memory Curator.
//!
//! Append-only JSONL file at `<memory_curator_root>/consumption.jsonl`. Each line
//! is one `ConsumptionLedgerEntry` recording a curator run: which traces it
//! consumed (per session, up to which event_idx), what actions it took, tokens
//! used, abstain reason if any, etc.
//!
//! Spec: docs/superpowers/specs/2026-05-21-memory-curator-design.md §8
//!
//! Robustness rules (per spec §8.3 + Risk→Detection):
//! - Every append is fsync'd immediately ("不丢事件")
//! - Malformed lines are silently skipped during scans (so a single corrupt line
//!   does not break the rest of the system)
//! - `recover_broken_ledger` can be called explicitly to quarantine a damaged
//!   ledger by renaming it to `consumption.broken-<unix_ms>.jsonl` and starting
//!   fresh.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::agent_contract::paths::CuratorPaths;
use crate::schema::ConsumptionLedgerEntry;

/// Append one entry to the ledger. Creates the file if missing. fsync per write.
pub fn append(paths: &CuratorPaths, entry: &ConsumptionLedgerEntry) -> std::io::Result<()> {
    std::fs::create_dir_all(&paths.memory_curator_root)?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&paths.ledger_file)?;
    let line = serde_json::to_string(entry)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
    writeln!(file, "{}", line)?;
    file.sync_all()?;
    Ok(())
}

/// Scan all ledger entries and return per-session-id the highest
/// `consumed_to_event_idx`. Sessions never appearing in any entry are absent
/// from the map. Malformed lines are silently skipped.
pub fn scan_consumed_cursors(paths: &CuratorPaths) -> std::io::Result<HashMap<String, u64>> {
    let mut map: HashMap<String, u64> = HashMap::new();
    if !paths.ledger_file.exists() {
        return Ok(map);
    }
    let file = File::open(&paths.ledger_file)?;
    let reader = BufReader::new(file);
    for line in reader.lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => continue,
        };
        if line.trim().is_empty() {
            continue;
        }
        let entry: ConsumptionLedgerEntry = match serde_json::from_str(&line) {
            Ok(e) => e,
            Err(_) => continue,
        };
        for ct in &entry.consumed_traces {
            map.entry(ct.session_id.clone())
                .and_modify(|v| {
                    if ct.consumed_to_event_idx > *v {
                        *v = ct.consumed_to_event_idx;
                    }
                })
                .or_insert(ct.consumed_to_event_idx);
        }
    }
    Ok(map)
}

/// Return the most recent `ended_at_ms` across all entries, or None if ledger
/// missing/empty/all-malformed.
pub fn last_run_ts_ms(paths: &CuratorPaths) -> std::io::Result<Option<i64>> {
    if !paths.ledger_file.exists() {
        return Ok(None);
    }
    let file = File::open(&paths.ledger_file)?;
    let reader = BufReader::new(file);
    let mut max: Option<i64> = None;
    for line in reader.lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => continue,
        };
        if line.trim().is_empty() {
            continue;
        }
        let entry: ConsumptionLedgerEntry = match serde_json::from_str(&line) {
            Ok(e) => e,
            Err(_) => continue,
        };
        max = Some(match max {
            Some(cur) if cur >= entry.ended_at_ms => cur,
            _ => entry.ended_at_ms,
        });
    }
    Ok(max)
}

/// If the ledger contains any unparseable line, rename it to
/// `consumption.broken-<unix_ms>.jsonl` and create an empty replacement.
/// Returns `Ok(true)` if recovery happened, `Ok(false)` otherwise.
pub fn recover_broken_ledger(paths: &CuratorPaths) -> std::io::Result<bool> {
    if !paths.ledger_file.exists() {
        return Ok(false);
    }
    // First pass: detect any unparseable line. Read entire file first, then
    // decide whether to rename (avoids racing with active readers).
    let content = std::fs::read_to_string(&paths.ledger_file)?;
    let mut any_broken = false;
    for line in content.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if serde_json::from_str::<ConsumptionLedgerEntry>(line).is_err() {
            any_broken = true;
            break;
        }
    }
    if !any_broken {
        return Ok(false);
    }
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let broken_path = paths
        .memory_curator_root
        .join(format!("consumption.broken-{}.jsonl", now_ms));
    std::fs::rename(&paths.ledger_file, &broken_path)?;
    File::create(&paths.ledger_file)?;
    Ok(true)
}

/// Count parseable entries (skips malformed lines).
pub fn entry_count(paths: &CuratorPaths) -> std::io::Result<usize> {
    if !paths.ledger_file.exists() {
        return Ok(0);
    }
    let file = File::open(&paths.ledger_file)?;
    let reader = BufReader::new(file);
    let mut count = 0usize;
    for line in reader.lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => continue,
        };
        if line.trim().is_empty() {
            continue;
        }
        if serde_json::from_str::<ConsumptionLedgerEntry>(&line).is_ok() {
            count += 1;
        }
    }
    Ok(count)
}

/// Legacy helper name: counts runs into outcome buckets over the last `last_n`
/// entries.
///
/// Abstain entries are counted under their abstain reason. Non-abstain entries
/// are counted under `"completed_with_write"` or `"completed_without_write"`
/// depending on whether the ledger entry recorded any durable actions.
/// Malformed lines are silently skipped.
pub fn count_runs_by_abstain_reason(
    paths: &CuratorPaths,
    last_n: usize,
) -> std::io::Result<HashMap<String, u32>> {
    let mut counts: HashMap<String, u32> = HashMap::new();
    if !paths.ledger_file.exists() {
        return Ok(counts);
    }
    // Read all entries, then take the last N.
    let file = File::open(&paths.ledger_file)?;
    let reader = BufReader::new(file);
    let mut entries: Vec<ConsumptionLedgerEntry> = Vec::new();
    for line in reader.lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => continue,
        };
        if line.trim().is_empty() {
            continue;
        }
        if let Ok(entry) = serde_json::from_str::<ConsumptionLedgerEntry>(&line) {
            entries.push(entry);
        }
    }
    // Take the last N entries (chronologically most recent).
    let start = entries.len().saturating_sub(last_n);
    for entry in &entries[start..] {
        let key = crate::schema::classify_ledger_outcome(entry);
        *counts.entry(key).or_insert(0) += 1;
    }
    Ok(counts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{
        AbstainReason, ConsumedTrace, ConsumptionLedgerEntry, TokensUsed, TriggerReason,
    };

    fn make_entry(id: &str, session_a_to: u64, ended_at: i64) -> ConsumptionLedgerEntry {
        ConsumptionLedgerEntry {
            curator_run_id: id.to_string(),
            started_at_ms: 0,
            ended_at_ms: ended_at,
            trigger_reason: TriggerReason::Manual,
            consumed_traces: vec![ConsumedTrace {
                session_id: "session_a".to_string(),
                consumed_event_count: session_a_to + 1,
                consumed_to_event_idx: session_a_to,
            }],
            actions: vec![],
            abstain: None,
            tokens_used: TokensUsed::default(),
            total_steps: 0,
            model: "test-model".to_string(),
            cozmio_version: "0.1.0".to_string(),
        }
    }

    fn make_entry_session(
        id: &str,
        session: &str,
        to_idx: u64,
        ended_at: i64,
    ) -> ConsumptionLedgerEntry {
        ConsumptionLedgerEntry {
            curator_run_id: id.to_string(),
            started_at_ms: 0,
            ended_at_ms: ended_at,
            trigger_reason: TriggerReason::Manual,
            consumed_traces: vec![ConsumedTrace {
                session_id: session.to_string(),
                consumed_event_count: to_idx + 1,
                consumed_to_event_idx: to_idx,
            }],
            actions: vec![],
            abstain: None,
            tokens_used: TokensUsed::default(),
            total_steps: 0,
            model: "test-model".to_string(),
            cozmio_version: "0.1.0".to_string(),
        }
    }

    fn paths_for(tmp: &tempfile::TempDir) -> CuratorPaths {
        CuratorPaths::from_app_paths(&cozmio_memory::utils::paths::AppPaths::new(tmp.path()))
    }

    #[test]
    fn append_creates_file_when_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let p = paths_for(&tmp);
        assert!(!p.ledger_file.exists());
        append(&p, &make_entry("r1", 5, 1000)).unwrap();
        assert!(p.ledger_file.exists());
        let content = std::fs::read_to_string(&p.ledger_file).unwrap();
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(lines.len(), 1);
        let parsed: ConsumptionLedgerEntry =
            serde_json::from_str(lines[0]).expect("first line must parse");
        assert_eq!(parsed.curator_run_id, "r1");
    }

    #[test]
    fn append_is_atomic_and_append_only() {
        let tmp = tempfile::tempdir().unwrap();
        let p = paths_for(&tmp);
        append(&p, &make_entry("r1", 5, 1000)).unwrap();
        append(&p, &make_entry("r2", 10, 2000)).unwrap();
        append(&p, &make_entry("r3", 15, 3000)).unwrap();
        let content = std::fs::read_to_string(&p.ledger_file).unwrap();
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(lines.len(), 3);
        let e0: ConsumptionLedgerEntry = serde_json::from_str(lines[0]).unwrap();
        let e1: ConsumptionLedgerEntry = serde_json::from_str(lines[1]).unwrap();
        let e2: ConsumptionLedgerEntry = serde_json::from_str(lines[2]).unwrap();
        assert_eq!(e0.curator_run_id, "r1");
        assert_eq!(e1.curator_run_id, "r2");
        assert_eq!(e2.curator_run_id, "r3");
    }

    #[test]
    fn scan_returns_empty_when_no_file() {
        let tmp = tempfile::tempdir().unwrap();
        let p = paths_for(&tmp);
        let cursors = scan_consumed_cursors(&p).unwrap();
        assert!(cursors.is_empty());
    }

    #[test]
    fn scan_returns_max_consumed_per_session() {
        let tmp = tempfile::tempdir().unwrap();
        let p = paths_for(&tmp);
        append(&p, &make_entry_session("r1", "session_a", 5, 1000)).unwrap();
        append(&p, &make_entry_session("r2", "session_a", 12, 2000)).unwrap();
        append(&p, &make_entry_session("r3", "session_b", 3, 3000)).unwrap();
        let cursors = scan_consumed_cursors(&p).unwrap();
        assert_eq!(cursors.len(), 2);
        assert_eq!(cursors.get("session_a"), Some(&12));
        assert_eq!(cursors.get("session_b"), Some(&3));
    }

    #[test]
    fn scan_silently_skips_malformed_line() {
        let tmp = tempfile::tempdir().unwrap();
        let p = paths_for(&tmp);
        append(&p, &make_entry_session("r1", "session_a", 5, 1000)).unwrap();
        // Inject a malformed line directly.
        {
            let mut f = OpenOptions::new()
                .append(true)
                .open(&p.ledger_file)
                .unwrap();
            writeln!(f, "this is not json at all !!!").unwrap();
        }
        append(&p, &make_entry_session("r2", "session_b", 9, 2000)).unwrap();
        let cursors = scan_consumed_cursors(&p).unwrap();
        assert_eq!(cursors.len(), 2);
        assert_eq!(cursors.get("session_a"), Some(&5));
        assert_eq!(cursors.get("session_b"), Some(&9));
    }

    #[test]
    fn last_run_ts_ms_returns_none_when_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let p = paths_for(&tmp);
        assert_eq!(last_run_ts_ms(&p).unwrap(), None);
    }

    #[test]
    fn last_run_ts_ms_returns_max() {
        let tmp = tempfile::tempdir().unwrap();
        let p = paths_for(&tmp);
        append(&p, &make_entry("r1", 1, 1000)).unwrap();
        append(&p, &make_entry("r2", 2, 5000)).unwrap();
        append(&p, &make_entry("r3", 3, 3000)).unwrap();
        assert_eq!(last_run_ts_ms(&p).unwrap(), Some(5000));
    }

    #[test]
    fn recover_broken_renames_and_creates_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let p = paths_for(&tmp);
        append(&p, &make_entry("r1", 1, 1000)).unwrap();
        {
            let mut f = OpenOptions::new()
                .append(true)
                .open(&p.ledger_file)
                .unwrap();
            writeln!(f, "garbage line").unwrap();
        }
        let recovered = recover_broken_ledger(&p).unwrap();
        assert!(recovered);
        // New empty replacement exists.
        assert!(p.ledger_file.exists());
        let content = std::fs::read_to_string(&p.ledger_file).unwrap();
        assert!(
            content.is_empty(),
            "replacement must be empty, got {:?}",
            content
        );
        // Quarantined file exists.
        let entries: Vec<_> = std::fs::read_dir(&p.memory_curator_root)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        let any_broken = entries
            .iter()
            .any(|n| n.starts_with("consumption.broken-") && n.ends_with(".jsonl"));
        assert!(
            any_broken,
            "expected a consumption.broken-*.jsonl file in {:?}",
            entries
        );
    }

    #[test]
    fn recover_broken_no_op_when_all_valid() {
        let tmp = tempfile::tempdir().unwrap();
        let p = paths_for(&tmp);
        append(&p, &make_entry("r1", 1, 1000)).unwrap();
        append(&p, &make_entry("r2", 2, 2000)).unwrap();
        append(&p, &make_entry("r3", 3, 3000)).unwrap();
        let before = std::fs::read_to_string(&p.ledger_file).unwrap();
        let recovered = recover_broken_ledger(&p).unwrap();
        assert!(!recovered);
        let after = std::fs::read_to_string(&p.ledger_file).unwrap();
        assert_eq!(before, after, "file must be unchanged");
    }

    #[test]
    fn entry_count_excludes_malformed() {
        let tmp = tempfile::tempdir().unwrap();
        let p = paths_for(&tmp);
        assert_eq!(entry_count(&p).unwrap(), 0);
        append(&p, &make_entry("r1", 1, 1000)).unwrap();
        append(&p, &make_entry("r2", 2, 2000)).unwrap();
        {
            let mut f = OpenOptions::new()
                .append(true)
                .open(&p.ledger_file)
                .unwrap();
            writeln!(f, "bogus").unwrap();
        }
        append(&p, &make_entry("r3", 3, 3000)).unwrap();
        assert_eq!(entry_count(&p).unwrap(), 3);
    }

    // ---------- RP-V2-3: count_runs_by_abstain_reason tests ----------

    fn make_entry_with_abstain(
        id: &str,
        session_a_to: u64,
        ended_at: i64,
        abstain: Option<AbstainReason>,
    ) -> ConsumptionLedgerEntry {
        ConsumptionLedgerEntry {
            curator_run_id: id.to_string(),
            started_at_ms: 0,
            ended_at_ms: ended_at,
            trigger_reason: TriggerReason::Manual,
            consumed_traces: vec![ConsumedTrace {
                session_id: "session_a".to_string(),
                consumed_event_count: session_a_to + 1,
                consumed_to_event_idx: session_a_to,
            }],
            actions: vec![],
            abstain,
            tokens_used: TokensUsed::default(),
            total_steps: 0,
            model: "test-model".to_string(),
            cozmio_version: "0.1.0".to_string(),
        }
    }

    fn make_entry_with_actions_and_abstain(
        id: &str,
        session_a_to: u64,
        ended_at: i64,
        actions: Vec<crate::schema::CuratorAction>,
        abstain: Option<AbstainReason>,
    ) -> ConsumptionLedgerEntry {
        ConsumptionLedgerEntry {
            curator_run_id: id.to_string(),
            started_at_ms: 0,
            ended_at_ms: ended_at,
            trigger_reason: TriggerReason::Manual,
            consumed_traces: vec![ConsumedTrace {
                session_id: "session_a".to_string(),
                consumed_event_count: session_a_to + 1,
                consumed_to_event_idx: session_a_to,
            }],
            actions,
            abstain,
            tokens_used: TokensUsed::default(),
            total_steps: 0,
            model: "test-model".to_string(),
            cozmio_version: "0.1.0".to_string(),
        }
    }

    #[test]
    fn count_runs_by_abstain_reason_groups_correctly() {
        let tmp = tempfile::tempdir().unwrap();
        let p = paths_for(&tmp);

        // 2 completed_without_write (no abstain, no durable actions)
        append(&p, &make_entry_with_abstain("r1", 1, 1000, None)).unwrap();
        append(&p, &make_entry_with_abstain("r2", 2, 2000, None)).unwrap();
        // 1 completed_with_write
        append(
            &p,
            &make_entry_with_actions_and_abstain(
                "r2b",
                2,
                2500,
                vec![crate::schema::CuratorAction::WriteMemory {
                    path: "facts/stable.md".to_string(),
                    operation: "create".to_string(),
                    evidence_refs_count: 1,
                }],
                None,
            ),
        )
        .unwrap();
        // 1 no_op_gate
        append(
            &p,
            &make_entry_with_abstain(
                "r3",
                3,
                3000,
                Some(AbstainReason {
                    reason: "no_op_gate".to_string(),
                    detail: None,
                }),
            ),
        )
        .unwrap();
        // 2 model_self_abstain
        append(
            &p,
            &make_entry_with_abstain(
                "r4",
                4,
                4000,
                Some(AbstainReason {
                    reason: "model_self_abstain".to_string(),
                    detail: None,
                }),
            ),
        )
        .unwrap();
        append(
            &p,
            &make_entry_with_abstain(
                "r5",
                5,
                5000,
                Some(AbstainReason {
                    reason: "model_self_abstain".to_string(),
                    detail: None,
                }),
            ),
        )
        .unwrap();

        let counts = count_runs_by_abstain_reason(&p, 100).unwrap();
        assert_eq!(counts.get("completed_without_write"), Some(&2));
        assert_eq!(counts.get("completed_with_write"), Some(&1));
        assert_eq!(counts.get("no_op_gate"), Some(&1));
        assert_eq!(counts.get("model_self_abstain"), Some(&2));
        assert_eq!(counts.len(), 4);
    }

    #[test]
    fn count_runs_by_abstain_reason_handles_empty_ledger() {
        let tmp = tempfile::tempdir().unwrap();
        let p = paths_for(&tmp);
        let counts = count_runs_by_abstain_reason(&p, 10).unwrap();
        assert!(counts.is_empty());
    }

    #[test]
    fn count_runs_by_abstain_reason_respects_last_n_limit() {
        let tmp = tempfile::tempdir().unwrap();
        let p = paths_for(&tmp);

        // 3 entries: r1 (completed_without_write), r2 (no_op_gate), r3 (completed_with_write)
        append(&p, &make_entry_with_abstain("r1", 1, 1000, None)).unwrap();
        append(
            &p,
            &make_entry_with_abstain(
                "r2",
                2,
                2000,
                Some(AbstainReason {
                    reason: "no_op_gate".to_string(),
                    detail: None,
                }),
            ),
        )
        .unwrap();
        append(
            &p,
            &make_entry_with_actions_and_abstain(
                "r3",
                3,
                3000,
                vec![crate::schema::CuratorAction::WriteMemory {
                    path: "procedures/step.md".to_string(),
                    operation: "update".to_string(),
                    evidence_refs_count: 1,
                }],
                None,
            ),
        )
        .unwrap();

        // last_n=2 should only count r2 and r3
        let counts = count_runs_by_abstain_reason(&p, 2).unwrap();
        assert_eq!(counts.get("completed_with_write"), Some(&1));
        assert_eq!(counts.get("no_op_gate"), Some(&1));
        assert_eq!(counts.len(), 2);
    }
}
