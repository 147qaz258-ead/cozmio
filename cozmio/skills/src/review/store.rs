use std::path::{Path, PathBuf};

use chrono::SecondsFormat;
use serde::{Deserialize, Serialize};

use super::generator::validate_draft_schema;
use super::types::{
    ReviewDraft, ReviewDraftIndexEntry, ReviewDraftModelFields, ReviewDraftRecord,
    ReviewDraftSourcePacket, ReviewDraftStatus, StoredReviewDraft,
};

const REVIEW_DRAFTS_DIR: &str = concat!("skill", "_drafts");

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct ReviewDraftIndex {
    drafts: Vec<ReviewDraftIndexEntry>,
}

pub fn drafts_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(REVIEW_DRAFTS_DIR)
}

pub fn store_new_draft(
    data_dir: &Path,
    source_packet: ReviewDraftSourcePacket,
    fields: ReviewDraftModelFields,
    generator_label: &str,
    prompt_hash: &str,
    model_output_hash: &str,
) -> Result<StoredReviewDraft, String> {
    let draft_id = format!("draft_{}", ulid::Ulid::new());
    let created_at = chrono::Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
    let source_hashes = source_packet
        .source_refs
        .iter()
        .map(|source_ref| source_ref.hash.clone())
        .collect::<Vec<_>>();
    let draft = ReviewDraft {
        draft_id: draft_id.clone(),
        status: ReviewDraftStatus::Draft,
        created_at,
        title: fields.title,
        source_packet,
        source_hashes,
        trigger_conditions: fields.trigger_conditions,
        non_triggers: fields.non_triggers,
        procedure: fields.procedure,
        gotchas: fields.gotchas,
        counterexamples: fields.counterexamples,
        required_evidence: fields.required_evidence,
        verification: fields.verification,
        open_questions: fields.open_questions,
    };
    validate_draft_schema(&draft)?;
    write_draft_files(
        data_dir,
        draft,
        Some((generator_label, prompt_hash, model_output_hash)),
    )
}

pub fn list_drafts(data_dir: &Path) -> Result<Vec<ReviewDraftIndexEntry>, String> {
    let mut index = load_index(data_dir)?;
    index.drafts.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(index.drafts)
}

pub fn get_draft(data_dir: &Path, draft_id: &str) -> Result<ReviewDraftRecord, String> {
    let dir = drafts_dir(data_dir);
    let json_path = dir.join(format!("{draft_id}.json"));
    let preview_path = dir.join(format!("{draft_id}.md"));
    let json = std::fs::read_to_string(&json_path)
        .map_err(|e| format!("read skill draft {}: {e}", json_path.display()))?;
    let draft: ReviewDraft =
        serde_json::from_str(&json).map_err(|e| format!("parse skill draft JSON: {e}"))?;
    validate_draft_schema(&draft)?;
    let preview_markdown =
        std::fs::read_to_string(&preview_path).unwrap_or_else(|_| render_preview(&draft));
    Ok(ReviewDraftRecord {
        draft,
        json_display_path: format!("{REVIEW_DRAFTS_DIR}/{draft_id}.json"),
        preview_display_path: format!("{REVIEW_DRAFTS_DIR}/{draft_id}.md"),
        preview_markdown,
    })
}

pub fn update_draft_status(
    data_dir: &Path,
    draft_id: &str,
    status: ReviewDraftStatus,
) -> Result<ReviewDraftRecord, String> {
    let mut record = get_draft(data_dir, draft_id)?;
    record.draft.status = status;
    validate_draft_schema(&record.draft)?;
    let stored = write_draft_files(data_dir, record.draft, None)?;
    append_audit(
        data_dir,
        serde_json::json!({
            "event": "status_updated",
            "draft_id": draft_id,
            "status": status,
        }),
    )?;
    Ok(stored.record)
}

fn write_draft_files(
    data_dir: &Path,
    draft: ReviewDraft,
    create_audit: Option<(&str, &str, &str)>,
) -> Result<StoredReviewDraft, String> {
    let dir = drafts_dir(data_dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("create review drafts dir: {e}"))?;

    let json_path = dir.join(format!("{}.json", draft.draft_id));
    let preview_path = dir.join(format!("{}.md", draft.draft_id));
    let preview = render_preview(&draft);
    let json =
        serde_json::to_string_pretty(&draft).map_err(|e| format!("serialize draft JSON: {e}"))?;
    std::fs::write(&json_path, json).map_err(|e| format!("write draft JSON: {e}"))?;
    std::fs::write(&preview_path, &preview).map_err(|e| format!("write draft preview: {e}"))?;
    upsert_index(data_dir, &draft)?;

    if let Some((generator_label, prompt_hash, model_output_hash)) = create_audit {
        append_audit(
            data_dir,
            serde_json::json!({
                "event": "created",
                "draft_id": draft.draft_id,
                "status": draft.status,
                "generator": generator_label,
                "prompt_hash": prompt_hash,
                "model_output_hash": model_output_hash,
                "source_refs": draft.source_packet.source_refs,
            }),
        )?;
    }

    Ok(StoredReviewDraft {
        record: ReviewDraftRecord {
            json_display_path: format!("{REVIEW_DRAFTS_DIR}/{}.json", draft.draft_id),
            preview_display_path: format!("{REVIEW_DRAFTS_DIR}/{}.md", draft.draft_id),
            preview_markdown: preview,
            draft,
        },
        json_path,
        preview_path,
    })
}

fn upsert_index(data_dir: &Path, draft: &ReviewDraft) -> Result<(), String> {
    let mut index = load_index(data_dir)?;
    index
        .drafts
        .retain(|entry| entry.draft_id != draft.draft_id);
    index.drafts.push(ReviewDraftIndexEntry {
        draft_id: draft.draft_id.clone(),
        status: draft.status,
        created_at: draft.created_at.clone(),
        title: draft.title.clone(),
        json_display_path: format!("{REVIEW_DRAFTS_DIR}/{}.json", draft.draft_id),
        preview_display_path: format!("{REVIEW_DRAFTS_DIR}/{}.md", draft.draft_id),
        source_hashes: draft.source_hashes.clone(),
    });
    index.drafts.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    let dir = drafts_dir(data_dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("create review drafts dir: {e}"))?;
    let json =
        serde_json::to_string_pretty(&index).map_err(|e| format!("serialize draft index: {e}"))?;
    std::fs::write(dir.join("index.json"), json).map_err(|e| format!("write draft index: {e}"))
}

fn load_index(data_dir: &Path) -> Result<ReviewDraftIndex, String> {
    let path = drafts_dir(data_dir).join("index.json");
    if !path.exists() {
        return Ok(ReviewDraftIndex::default());
    }
    let json = std::fs::read_to_string(&path).map_err(|e| format!("read draft index: {e}"))?;
    serde_json::from_str(&json).map_err(|e| format!("parse draft index: {e}"))
}

fn append_audit(data_dir: &Path, mut value: serde_json::Value) -> Result<(), String> {
    let dir = drafts_dir(data_dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("create review drafts dir: {e}"))?;
    value["ts"] =
        serde_json::Value::String(chrono::Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true));
    let line = serde_json::to_string(&value).map_err(|e| format!("serialize audit event: {e}"))?;
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("audit.jsonl"))
        .map_err(|e| format!("open draft audit: {e}"))?;
    writeln!(file, "{line}").map_err(|e| format!("write draft audit: {e}"))
}

fn render_preview(draft: &ReviewDraft) -> String {
    let mut out = String::new();
    out.push_str("# ");
    out.push_str(&draft.title);
    out.push_str("\n\n");
    out.push_str(&format!(
        "- draft_id: {}\n- status: {:?}\n- created_at: {}\n\n",
        draft.draft_id, draft.status, draft.created_at
    ));
    out.push_str("## Source\n");
    for source_ref in &draft.source_packet.source_refs {
        out.push_str(&format!(
            "- {} {} {} {}\n",
            source_ref.kind, source_ref.display_path, source_ref.span, source_ref.hash
        ));
    }
    render_section(&mut out, "Trigger Conditions", &draft.trigger_conditions);
    render_section(&mut out, "Non Triggers", &draft.non_triggers);
    render_section(&mut out, "Procedure", &draft.procedure);
    render_section(&mut out, "Gotchas", &draft.gotchas);
    render_section(&mut out, "Counterexamples", &draft.counterexamples);
    render_section(&mut out, "Required Evidence", &draft.required_evidence);
    render_section(&mut out, "Verification", &draft.verification);
    render_section(&mut out, "Open Questions", &draft.open_questions);
    out
}

fn render_section(out: &mut String, title: &str, values: &[String]) {
    out.push_str("\n## ");
    out.push_str(title);
    out.push('\n');
    if values.is_empty() {
        out.push_str("- \n");
        return;
    }
    for value in values {
        out.push_str("- ");
        out.push_str(value);
        out.push('\n');
    }
}
