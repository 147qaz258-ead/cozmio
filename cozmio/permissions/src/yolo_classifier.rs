//! YOLO classifier: auto mode security classification.
//!
//! Determines whether agent actions should be allowed or blocked using
//! a machine-learning classifier. Supports tool_use and 2-stage XML
//! classifier paths.
//!
//! This module re-exports all public items from the yolo_classifier_*
//! submodules so that existing `use` paths continue to work.

// Re-export public items from submodules
pub use super::yolo_classifier_inference::{
    classify_yolo_action, classify_yolo_action_xml, combine_usage, detect_prompt_too_long,
    dump_error_prompts, extract_request_id, extract_usage,
    get_auto_mode_classifier_error_dump_path, get_auto_mode_classifier_transcript,
    get_classifier_model, get_classifier_thinking_config, get_two_stage_mode,
    is_two_stage_classifier_enabled, log_auto_mode_outcome, maybe_dump_auto_mode, parse_xml_block,
    parse_xml_reason, parse_xml_thinking, resolve_two_stage_classifier, strip_thinking,
    AutoModeOutcomeExtra, DumpContextInfo,
};
pub use super::yolo_classifier_prompt::{
    build_claude_md_message, build_default_external_system_prompt, build_yolo_system_prompt,
    extract_tagged_bullets, get_default_external_auto_mode_rules, is_env_defined_falsy,
    is_env_truthy, is_jsonl_transcript_enabled, is_using_external_permissions,
    replace_output_format_with_xml, POWERSHELL_DENY_GUIDANCE,
};
pub use super::yolo_classifier_transcript::{
    build_transcript_entries, build_transcript_for_classifier, format_action_for_classifier,
    format_action_for_classifier as format_action_for_classifier_prompt, to_compact,
    to_compact_block, ClassifierMessage, ClassifierTool as YoloClassifierTool, ContentBlockType,
    MessageContent, PromptValue, TextContentBlock,
};
pub use super::yolo_classifier_types::{
    AutoModeConfig, AutoModeOutcome, AutoModeRules, ClassifierApi, ClassifierApiResponse,
    ClassifierError, ClassifierQueryOptions, ClassifierUsage, ContentBlock, MessageParam,
    PromptLengths, PromptTooLongInfo, TextBlockParam, TranscriptBlock, TranscriptEntry,
    TranscriptRole, TwoStageClassifierSetting, TwoStageMode, YoloClassifierResult,
    YOLO_CLASSIFIER_TOOL_NAME,
};
