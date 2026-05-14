pub const EPISODE_LAYER: &str = "episode";
pub const REFLECTION_LAYER: &str = "reflection";
pub const PROCEDURE_LAYER: &str = "procedure";
pub const HOT_CONTEXT_PROPOSAL_LAYER: &str = "hot_context_proposal";

pub fn is_supported_memory_layer(layer: &str) -> bool {
    matches!(
        layer,
        EPISODE_LAYER | REFLECTION_LAYER | PROCEDURE_LAYER | HOT_CONTEXT_PROPOSAL_LAYER
    )
}

pub fn is_hot_context_proposal_layer(layer: &str) -> bool {
    layer == HOT_CONTEXT_PROPOSAL_LAYER
}

pub fn is_runtime_recall_admissible_layer(layer: &str) -> bool {
    !is_hot_context_proposal_layer(layer)
}

pub fn is_consolidation_related_memory_layer(layer: &str) -> bool {
    !is_hot_context_proposal_layer(layer)
}

pub fn is_compaction_source_memory_layer(layer: &str) -> bool {
    !is_hot_context_proposal_layer(layer)
}
