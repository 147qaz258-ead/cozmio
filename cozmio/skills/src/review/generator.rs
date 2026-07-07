use std::path::Path;

use async_trait::async_trait;

use cozmio_context::config::Config;
use cozmio_recall::provider::{
    create_provider_with_source, ChatMessage, ChatProvider, NoopChatChunkSink,
};

use super::source::collect_recall_source_packet;
use super::store::store_new_draft;
use super::types::{
    ReviewDraft, ReviewDraftModelFields, ReviewDraftSourcePacket, StoredReviewDraft,
};

#[async_trait]
pub trait ReviewDraftGenerator: Send + Sync {
    fn generator_label(&self) -> &str;
    async fn generate_json(&self, prompt: &str) -> Result<String, String>;
}

pub struct ConfiguredReviewDraftGenerator {
    provider: Box<dyn ChatProvider>,
}

impl ConfiguredReviewDraftGenerator {
    pub fn from_config(config: &Config) -> Result<Self, String> {
        let provider = create_provider_with_source(config, "recall_agent")?;
        Ok(Self { provider })
    }
}

#[async_trait]
impl ReviewDraftGenerator for ConfiguredReviewDraftGenerator {
    fn generator_label(&self) -> &str {
        self.provider.provider_type()
    }

    async fn generate_json(&self, prompt: &str) -> Result<String, String> {
        let messages = vec![
            ChatMessage {
                role: "system".to_string(),
                content: skill_review_system_prompt(),
                thinking: None,
                tool_calls: None,
                images: None,
            },
            ChatMessage {
                role: "user".to_string(),
                content: prompt.to_string(),
                thinking: None,
                tool_calls: None,
                images: None,
            },
        ];
        let mut sink = NoopChatChunkSink;
        let response = self
            .provider
            .chat_with_chunks(&messages, &[], &mut sink)
            .await?;
        if response.content.trim().is_empty() {
            return Err("skill draft model returned empty content".to_string());
        }
        Ok(response.content)
    }
}

pub struct FixtureReviewDraftGenerator;

#[async_trait]
impl ReviewDraftGenerator for FixtureReviewDraftGenerator {
    fn generator_label(&self) -> &str {
        "fixture"
    }

    async fn generate_json(&self, _prompt: &str) -> Result<String, String> {
        Ok(serde_json::json!({
            "title": "Recall Trace Skill Draft Fixture",
            "trigger_conditions": ["Use when a user explicitly asks to turn a bounded Recall session trace into a reviewed skill draft."],
            "non_triggers": ["Do not use for automatic skill discovery or background screen behavior."],
            "procedure": ["Collect the selected Recall trace packet.", "Preserve display paths and hashes.", "Generate a review-only draft with open questions."],
            "gotchas": ["The draft is not an installed skill.", "Source hashes must stay attached to the review artifact."],
            "counterexamples": ["A single unrelated chat message is not enough evidence for a reusable skill."],
            "required_evidence": ["A bounded Recall trace source ref.", "A schema validation result.", "A pollution check for skill and memory directories."],
            "verification": ["Run the skill draft fixture verifier.", "Confirm the stored JSON contains every required field."],
            "open_questions": ["Which parts should be edited before export?"]
        }).to_string())
    }
}

pub async fn create_from_recall_session_with_generator(
    data_dir: &Path,
    session_id: &str,
    turn_id: Option<String>,
    max_events: Option<usize>,
    generator: &dyn ReviewDraftGenerator,
) -> Result<StoredReviewDraft, String> {
    let source_packet = collect_recall_source_packet(data_dir, session_id, turn_id, max_events)?;
    let prompt = build_generation_prompt(&source_packet)?;
    let prompt_hash = format!("sha256:{}", sha256::digest(prompt.as_bytes()));
    let model_output = generator.generate_json(&prompt).await?;
    let model_output_hash = format!("sha256:{}", sha256::digest(model_output.as_bytes()));
    let fields = parse_model_fields(&model_output)?;
    validate_model_fields(&fields)?;
    store_new_draft(
        data_dir,
        source_packet,
        fields,
        generator.generator_label(),
        &prompt_hash,
        &model_output_hash,
    )
}

fn skill_review_system_prompt() -> String {
    "Return only JSON for a reviewed Codex skill draft. Do not install, write files, or invent sources. Use only the supplied source packet. Required JSON keys: title, trigger_conditions, non_triggers, procedure, gotchas, counterexamples, required_evidence, verification, open_questions.".to_string()
}

fn build_generation_prompt(source_packet: &ReviewDraftSourcePacket) -> Result<String, String> {
    let packet_json = serde_json::to_string_pretty(source_packet)
        .map_err(|e| format!("serialize source packet: {e}"))?;
    Ok(format!(
        "Create a review-only skill draft from this bounded Recall source packet.\n\nConstraints:\n- Status is draft; do not install or export.\n- Keep claims tied to the supplied source packet.\n- Put uncertainty in open_questions.\n\nSource packet:\n```json\n{packet_json}\n```"
    ))
}

pub fn parse_model_fields(model_output: &str) -> Result<ReviewDraftModelFields, String> {
    let json_text = extract_json_object(model_output)?;
    serde_json::from_str::<ReviewDraftModelFields>(&json_text)
        .map_err(|e| format!("skill draft schema validation failed: {e}"))
}

pub fn validate_model_fields(fields: &ReviewDraftModelFields) -> Result<(), String> {
    if fields.title.trim().is_empty() {
        return Err("skill draft title must not be empty".to_string());
    }
    require_non_empty("trigger_conditions", &fields.trigger_conditions)?;
    require_non_empty("non_triggers", &fields.non_triggers)?;
    require_non_empty("procedure", &fields.procedure)?;
    require_non_empty("gotchas", &fields.gotchas)?;
    require_non_empty("counterexamples", &fields.counterexamples)?;
    require_non_empty("required_evidence", &fields.required_evidence)?;
    require_non_empty("verification", &fields.verification)?;
    Ok(())
}

pub fn validate_draft_schema(draft: &ReviewDraft) -> Result<(), String> {
    validate_model_fields(&ReviewDraftModelFields {
        title: draft.title.clone(),
        trigger_conditions: draft.trigger_conditions.clone(),
        non_triggers: draft.non_triggers.clone(),
        procedure: draft.procedure.clone(),
        gotchas: draft.gotchas.clone(),
        counterexamples: draft.counterexamples.clone(),
        required_evidence: draft.required_evidence.clone(),
        verification: draft.verification.clone(),
        open_questions: draft.open_questions.clone(),
    })?;
    if draft.draft_id.trim().is_empty() || draft.created_at.trim().is_empty() {
        return Err("skill draft id and created_at are required".to_string());
    }
    if draft.source_packet.source_refs.is_empty() || draft.source_hashes.is_empty() {
        return Err("skill draft source packet and hashes are required".to_string());
    }
    Ok(())
}

fn require_non_empty(field: &str, values: &[String]) -> Result<(), String> {
    if values.iter().any(|value| !value.trim().is_empty()) {
        Ok(())
    } else {
        Err(format!("skill draft field must not be empty: {field}"))
    }
}

fn extract_json_object(text: &str) -> Result<String, String> {
    let trimmed = text.trim();
    if trimmed.starts_with('{') && trimmed.ends_with('}') {
        return Ok(trimmed.to_string());
    }
    let Some(start) = trimmed.find('{') else {
        return Err("model output did not contain a JSON object".to_string());
    };
    let Some(end) = trimmed.rfind('}') else {
        return Err("model output did not contain a complete JSON object".to_string());
    };
    if start >= end {
        return Err("model output JSON object bounds are invalid".to_string());
    }
    Ok(trimmed[start..=end].to_string())
}
