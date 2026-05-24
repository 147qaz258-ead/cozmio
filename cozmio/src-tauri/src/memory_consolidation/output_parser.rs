use super::types::*;

/// Strip markdown code fences (```json, ```, ```text) from model output.
pub(super) fn strip_markdown_fences(text: &str) -> String {
    let trimmed = text.trim();
    // Remove opening fence
    let after_open = if trimmed.starts_with("```json") {
        trimmed.strip_prefix("```json").unwrap_or(trimmed)
    } else if trimmed.starts_with("```text") {
        trimmed.strip_prefix("```text").unwrap_or(trimmed)
    } else if trimmed.starts_with("```") {
        trimmed.strip_prefix("```").unwrap_or(trimmed)
    } else {
        trimmed
    };
    // Remove closing fence
    let after_close = after_open.trim_end();
    if let Some(inner) = after_close.strip_suffix("```") {
        inner.trim_end().to_string()
    } else {
        after_close.to_string()
    }
}

/// Extract the first JSON object from text that may contain surrounding prose.
/// Returns None if no `{...}` found.
pub(super) fn extract_json_object(text: &str) -> Option<&str> {
    let start = text.find('{')?;
    // Find matching closing brace by counting nesting depth
    let mut depth = 0;
    let mut end = start;
    for (i, ch) in text[start..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end = start + i + 1;
                    break;
                }
            }
            _ => {}
        }
    }
    if depth == 0 && end > start {
        Some(&text[start..end])
    } else {
        None
    }
}

/// Parse model JSON output into MemoryOperationInput list.
/// Returns error if JSON is malformed or operations fail validation.
/// Abstain operations with no body are valid and returned as-is.
pub(super) fn parse_consolidation_model_output(
    output: &str,
) -> Result<Vec<MemoryOperationInput>, String> {
    #[derive(serde::Deserialize)]
    struct OperationsWrapper {
        operations: Vec<RawOperation>,
    }
    #[derive(serde::Deserialize)]
    struct RawOperation {
        operation_type: String,
        layer: Option<String>,
        body: Option<String>,
        source_refs: Option<Vec<String>>,
        target_memory_id: Option<String>,
    }

    let trimmed = output.trim();

    // Sanitize: strip markdown fences and extract JSON object
    let sanitized = strip_markdown_fences(trimmed);
    let json_str = extract_json_object(&sanitized).unwrap_or(&sanitized);

    let wrapper: OperationsWrapper =
        serde_json::from_str(json_str).map_err(|e| format!("JSON parse error: {}", e))?;

    let mut results = Vec::with_capacity(wrapper.operations.len());
    for (i, op) in wrapper.operations.into_iter().enumerate() {
        validate_operation_type(&op.operation_type)
            .map_err(|err| format!("operation[{}]: {}", i, err))?;
        if let Some(ref layer) = op.layer {
            validate_layer(layer).map_err(|err| format!("operation[{}]: {}", i, err))?;
        }
        // For non-abstain, body is required by validate_memory_operation but source_refs can be empty
        // if the consolidation prompt itself provides implicit source context.
        let input = MemoryOperationInput {
            operation_type: op.operation_type,
            layer: op.layer,
            body: op.body,
            source_refs: op.source_refs.unwrap_or_default(),
            target_memory_id: op.target_memory_id,
            producer: Some("consolidation-agent".to_string()),
        };
        results.push(input);
    }
    Ok(results)
}

pub(super) fn validate_operation_type(operation_type: &str) -> Result<(), String> {
    match operation_type {
        REMEMBER_EPISODE | REMEMBER_REFLECTION | REMEMBER_SKILL | UPDATE_HOT_CONTEXT
        | REMOVE_OR_SUPERSEDE | ABSTAIN => Ok(()),
        other => Err(format!("Unsupported operation_type: {other}")),
    }
}

pub(super) fn validate_layer(layer: &str) -> Result<(), String> {
    if crate::memory_consolidation::is_supported_memory_layer(layer) {
        Ok(())
    } else {
        Err(format!("Unsupported layer: {layer}"))
    }
}

pub(super) fn required_layer_for_operation(operation_type: &str) -> Option<&'static str> {
    match operation_type {
        REMEMBER_EPISODE => Some(crate::memory_consolidation::EPISODE_LAYER),
        REMEMBER_REFLECTION => Some(crate::memory_consolidation::REFLECTION_LAYER),
        REMEMBER_SKILL => Some(crate::memory_consolidation::PROCEDURE_LAYER),
        UPDATE_HOT_CONTEXT => Some(crate::memory_consolidation::HOT_CONTEXT_PROPOSAL_LAYER),
        _ => None,
    }
}

pub(super) fn layer_for_operation(input: &MemoryOperationInput) -> Result<Option<String>, String> {
    match input.operation_type.as_str() {
        REMEMBER_EPISODE | REMEMBER_REFLECTION | REMEMBER_SKILL | UPDATE_HOT_CONTEXT => {
            let required = required_layer_for_operation(&input.operation_type)
                .ok_or_else(|| format!("Unsupported operation_type: {}", input.operation_type))?;
            if let Some(layer) = input
                .layer
                .as_deref()
                .map(str::trim)
                .filter(|layer| !layer.is_empty())
            {
                validate_layer(layer)?;
                if layer != required {
                    return Err(format!(
                        "operation_type {} requires layer {}, got {}",
                        input.operation_type, required, layer
                    ));
                }
            }
            Ok(Some(required.to_string()))
        }
        REMOVE_OR_SUPERSEDE => {
            if let Some(layer) = input
                .layer
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                validate_layer(layer)?;
                Ok(Some(layer.to_string()))
            } else {
                Ok(None)
            }
        }
        ABSTAIN => Ok(None),
        other => Err(format!("Unsupported operation_type: {other}")),
    }
}

pub(super) fn required_body(input: &MemoryOperationInput) -> Result<Option<String>, String> {
    let body = input
        .body
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    match input.operation_type.as_str() {
        REMEMBER_EPISODE | REMEMBER_REFLECTION | REMEMBER_SKILL | UPDATE_HOT_CONTEXT => body
            .map(str::to_string)
            .ok_or_else(|| format!("body is required for {}", input.operation_type))
            .map(Some),
        REMOVE_OR_SUPERSEDE | ABSTAIN => Ok(body.map(str::to_string)),
        other => Err(format!("Unsupported operation_type: {other}")),
    }
}

pub(super) fn validate_source_refs_against_packet(
    input_refs: &[String],
    packet: &ConsolidationPacket,
) -> Result<Vec<String>, String> {
    let normalized = super::normalize_source_refs(input_refs);
    let packet_refs = packet
        .sources
        .iter()
        .map(|source| source.source_ref.as_str())
        .collect::<std::collections::BTreeSet<_>>();

    for source_ref in &normalized {
        if !packet_refs.contains(source_ref.as_str()) {
            return Err(format!("Unknown source_ref: {source_ref}"));
        }
    }

    Ok(normalized)
}

pub(super) fn validate_memory_operation(
    input: &MemoryOperationInput,
    packet: &ConsolidationPacket,
) -> Result<(Option<String>, Option<String>, Vec<String>, String), String> {
    validate_operation_type(&input.operation_type)?;
    let layer = layer_for_operation(input)?;
    let body = required_body(input)?;
    let source_refs = validate_source_refs_against_packet(&input.source_refs, packet)?;

    if input.operation_type != ABSTAIN && source_refs.is_empty() {
        return Err("source_refs must be non-empty except for abstain".to_string());
    }

    if input.operation_type == REMOVE_OR_SUPERSEDE {
        let target = input
            .target_memory_id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .ok_or_else(|| "target_memory_id is required for remove_or_supersede".to_string())?;
        if target.parse::<i64>().is_err() {
            return Err(format!("target_memory_id must be numeric: {target}"));
        }
    }

    let producer = input
        .producer
        .as_deref()
        .map(str::trim)
        .filter(|producer| !producer.is_empty())
        .unwrap_or(DEFAULT_PRODUCER)
        .to_string();

    Ok((layer, body, source_refs, producer))
}
