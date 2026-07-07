//! One-shot migrations for `screen_memory.db`.
//!
//! WIRE-05 (mainline-wiring-anchor §3.4 / mainline-wiring-fixes-design §3.4):
//! `frames.window_event_id` was always written as None for ~33 k historical
//! rows, even though `reader.rs` joins on it. This module backfills those
//! rows by joining each frame to the most recent `window_events` row
//! whose `timestamp_ms` is ≤ the frame's. The same join shape is applied
//! at write time inside `capture::supervisor::lookup_window_event_id_at`,
//! so post-migration runs need only fix history.
//!
//! Idempotency: each migration tags itself in the existing `import_state`
//! table. Re-running `run_migrations` on a clean / already-migrated DB
//! is a no-op (logs `already applied`).
//!
//! Failure mode: migration errors are logged at error and do NOT propagate.
//! The next startup retries (the `import_state` row is only inserted on
//! success).

use std::path::Path;

use rusqlite::Connection;

const MIGRATION_KEY_BACKFILL_FRAME_WINDOW_EVENT: &str = "migration_v1_backfill_frame_window_event";

/// Run all pending migrations. Called once at main.rs startup, after the
/// schema is ensured.
///
/// Bronze §2 compliance:
/// - Migrations only relate already-existing rows (frames row + nearest
///   window_events row). They do not invent fields, threshold-filter,
///   or paraphrase.
/// - We use a single SQL UPDATE with a correlated SELECT subquery so the
///   join shape matches `lookup_window_event_id_at` byte-for-byte
///   (`timestamp_ms <= frames.timestamp_ms ORDER BY timestamp_ms DESC LIMIT 1`).
pub fn run_migrations(db_path: &Path) {
    if let Err(e) = backfill_frame_window_event_id(db_path) {
        log::error!("[migrations] backfill_frame_window_event_id failed: {}", e);
        // intentional: do not propagate; next startup will retry.
    }
}

fn backfill_frame_window_event_id(db_path: &Path) -> rusqlite::Result<()> {
    let conn = Connection::open(db_path)?;

    // Idempotency probe.
    let already_done: bool = conn
        .query_row(
            "SELECT 1 FROM import_state WHERE import_key = ?1",
            [MIGRATION_KEY_BACKFILL_FRAME_WINDOW_EVENT],
            |_| Ok(true),
        )
        .unwrap_or(false);
    if already_done {
        log::info!(
            "[migrations] backfill_frame_window_event_id: already applied (key={})",
            MIGRATION_KEY_BACKFILL_FRAME_WINDOW_EVENT
        );
        return Ok(());
    }

    let started_at = std::time::Instant::now();
    let updated = conn.execute(
        "UPDATE frames SET window_event_id = (
            SELECT event_id FROM window_events
            WHERE window_events.timestamp_ms <= frames.timestamp_ms
            ORDER BY window_events.timestamp_ms DESC LIMIT 1
        ) WHERE window_event_id IS NULL",
        [],
    )?;
    log::info!(
        "[migrations] backfill_frame_window_event_id: updated {} rows in {:.2}s",
        updated,
        started_at.elapsed().as_secs_f32()
    );

    // Tag as done. import_state was originally introduced for fact_stream
    // bookmarks; we reuse it as a generic migration ledger so we do not
    // need a new table.
    conn.execute(
        "INSERT OR REPLACE INTO import_state (import_key, last_timestamp_ms, last_source_id) \
         VALUES (?1, ?2, ?3)",
        rusqlite::params![
            MIGRATION_KEY_BACKFILL_FRAME_WINDOW_EVENT,
            chrono::Local::now().timestamp_millis(),
            "v1",
        ],
    )?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::schema::ensure_schema;
    use crate::storage::writer::{create_writer_channel, WriteRequest};
    use crate::types::{FrameFact, WindowEventFact};
    use std::path::PathBuf;

    /// Build a temp DB with schema applied.
    fn fresh_db() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("screen_memory.db");
        ensure_schema(&db).unwrap();
        (tmp, db)
    }

    fn mk_frame(ts_ms: i64) -> FrameFact {
        FrameFact {
            frame_id: ulid::Ulid::new().to_string(),
            timestamp_ms: ts_ms,
            video_path: "v.mp4".into(),
            offset_ms: 0,
            segment_id: "seg".into(),
            window_event_id: None,
            ocr_status: "pending".into(),
            storage_kind: "mp4".into(),
            ocr_inherited_from_frame_id: None,
            ocr_rect_x: None,
            ocr_rect_y: None,
            ocr_rect_w: None,
            ocr_rect_h: None,
            ocr_rect_reason: None,
        }
    }

    fn mk_event(ts_ms: i64, label: &str) -> WindowEventFact {
        WindowEventFact {
            event_id: format!("evt-{}", label),
            timestamp_ms: ts_ms,
            trigger_reason: "WindowChange".into(),
            window_title: Some(label.into()),
            process_name: Some("p.exe".into()),
            pid: Some(1),
            cwd: None,
            nearest_frame_id: None,
            screen_rect_x: None,
            screen_rect_y: None,
            screen_rect_w: None,
            screen_rect_h: None,
        }
    }

    #[test]
    fn migration_backfills_window_event_id_by_nearest_prior_event() {
        let (_tmp, db) = fresh_db();

        // Seed: one event at t=1000, one at t=3000; frames at 500, 1500, 4000.
        // Expected join:
        //   t=500  → no qualifying event → NULL (left as-is)
        //   t=1500 → event_id=evt-A (ts=1000)
        //   t=4000 → event_id=evt-B (ts=3000)
        let (tx, rx) = create_writer_channel();
        tx.send(WriteRequest::AppendWindowEvents(vec![
            mk_event(1000, "A"),
            mk_event(3000, "B"),
        ]))
        .unwrap();
        tx.send(WriteRequest::AppendFrames(vec![
            mk_frame(500),
            mk_frame(1500),
            mk_frame(4000),
        ]))
        .unwrap();
        drop(tx);
        let mut writer = crate::storage::writer::ScreenMemoryWriter::new(&db, rx).unwrap();
        writer.flush_pending().unwrap();

        // Sanity: pre-migration, all three frames have NULL window_event_id.
        {
            let conn = Connection::open(&db).unwrap();
            let null_count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM frames WHERE window_event_id IS NULL",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(null_count, 3, "expected 3 NULL frames pre-migration");
        }

        run_migrations(&db);

        let conn = Connection::open(&db).unwrap();
        // t=500 stays NULL (no event at or before).
        let null_for_500: bool = conn
            .query_row(
                "SELECT window_event_id IS NULL FROM frames WHERE timestamp_ms = 500",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(null_for_500, "frame at ts=500 must remain NULL");

        let eid_1500: String = conn
            .query_row(
                "SELECT window_event_id FROM frames WHERE timestamp_ms = 1500",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(eid_1500, "evt-A");

        let eid_4000: String = conn
            .query_row(
                "SELECT window_event_id FROM frames WHERE timestamp_ms = 4000",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(eid_4000, "evt-B");
    }

    #[test]
    fn migration_is_idempotent() {
        let (_tmp, db) = fresh_db();
        // First run on empty DB tags as done.
        run_migrations(&db);

        // Second run is a no-op (we cannot easily probe stdout, but at
        // minimum it must not error).
        run_migrations(&db);

        // import_state has a single row for our key.
        let conn = Connection::open(&db).unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM import_state WHERE import_key = ?1",
                [MIGRATION_KEY_BACKFILL_FRAME_WINDOW_EVENT],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            count, 1,
            "import_state must hold exactly one row for migration key"
        );
    }
}
