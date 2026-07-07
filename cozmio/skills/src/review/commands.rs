use super::generator::{create_from_recall_session_with_generator, ConfiguredReviewDraftGenerator};
use super::store::{get_draft, list_drafts, update_draft_status};
use super::types::{ReviewDraftIndexEntry, ReviewDraftRecord, ReviewDraftStatus};

fn data_dir() -> std::path::PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("cozmio")
}

pub async fn skill_review_create_from_recall_session(
    session_id: String,
    turn_id: Option<String>,
    max_events: Option<usize>,
) -> Result<ReviewDraftRecord, String> {
    let cfg = cozmio_context::config::Config::default();
    let generator = ConfiguredReviewDraftGenerator::from_config(&cfg)?;
    let stored = create_from_recall_session_with_generator(
        &data_dir(),
        &session_id,
        turn_id,
        max_events,
        &generator,
    )
    .await?;
    Ok(stored.record)
}

pub fn skill_review_list() -> Result<Vec<ReviewDraftIndexEntry>, String> {
    list_drafts(&data_dir())
}

pub fn skill_review_get(draft_id: String) -> Result<ReviewDraftRecord, String> {
    get_draft(&data_dir(), &draft_id)
}

pub fn skill_review_update_status(
    draft_id: String,
    status: String,
) -> Result<ReviewDraftRecord, String> {
    let status = ReviewDraftStatus::parse(&status)?;
    update_draft_status(&data_dir(), &draft_id, status)
}
