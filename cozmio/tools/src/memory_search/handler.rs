//! HTTP handler for `GET /tools/memory_search`. Serializes ToolError to the
//! right StatusCode + body via the shared `map_tool_error`.

use axum::extract::{Query, State};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;

use super::super::map_tool_error;
use super::super::ToolContext;
use crate::AppState;

#[derive(Deserialize, Debug, Default)]
pub struct MemorySearchQuery {
    pub text: String,
    #[serde(default)]
    pub time_range: Option<String>,
    pub time_range_from: Option<i64>,
    pub time_range_to: Option<i64>,
    #[serde(default)]
    pub sources: Option<String>,
    #[serde(default)]
    pub tags: Option<String>,
    #[serde(default)]
    pub limit: Option<usize>,
}

pub async fn memory_search_handler(
    State(state): State<AppState>,
    Query(q): Query<MemorySearchQuery>,
) -> Response {
    let ctx = ToolContext::from_data_dir(state.data_dir.clone());

    let sources = q.sources.as_ref().and_then(|s| parse_string_list(s));
    let sources = sources.filter(|v| !v.is_empty());

    let tags = q.tags.as_ref().and_then(|s| parse_string_list(s));
    let tags = tags.filter(|v| !v.is_empty());

    let time_range = if let Some(serialized) = q.time_range.as_deref() {
        parse_time_range(serialized)
    } else if q.time_range_from.is_some() || q.time_range_to.is_some() {
        Some(super::TimeRange {
            from: q.time_range_from,
            to: q.time_range_to,
        })
    } else {
        None
    };

    let search_query = super::SearchQuery {
        text: q.text,
        time_range,
        sources,
        tags,
        limit: q.limit,
    };

    match super::tool_memory_search(&ctx, &search_query) {
        Ok(result) => (
            axum::http::StatusCode::OK,
            Json(serde_json::to_value(&result).unwrap_or_default()),
        )
            .into_response(),
        Err(e) => map_tool_error(e),
    }
}

fn parse_string_list(value: &str) -> Option<Vec<String>> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with('[') {
        return serde_json::from_str::<Vec<String>>(trimmed)
            .ok()
            .map(|values| {
                values
                    .into_iter()
                    .map(|value| value.trim().to_string())
                    .filter(|value| !value.is_empty())
                    .collect()
            });
    }
    Some(
        trimmed
            .split(',')
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .collect(),
    )
}

fn parse_time_range(value: &str) -> Option<super::TimeRange> {
    serde_json::from_str::<super::TimeRange>(value).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_model_schema_arrays_from_query_string() {
        assert_eq!(
            parse_string_list("[\"screen_capture\",\"write_tool\"]").unwrap(),
            vec!["screen_capture".to_string(), "write_tool".to_string()]
        );
        assert_eq!(
            parse_string_list("screen_capture, write_tool").unwrap(),
            vec!["screen_capture".to_string(), "write_tool".to_string()]
        );
    }

    #[test]
    fn parses_model_schema_time_range_from_query_string() {
        let parsed = parse_time_range("{\"from\":100,\"to\":200}").unwrap();
        assert_eq!(parsed.from, Some(100));
        assert_eq!(parsed.to, Some(200));
    }
}
