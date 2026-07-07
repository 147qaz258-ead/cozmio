//! API query hook helper.
//!
//! Provides a factory function that creates post-sampling hooks which query the
//! model (non-streaming) and parse the response into a typed result.

use std::sync::Arc;

use uuid::Uuid;

use crate::post_sampling_hooks::{PostSamplingHookFn, ReplHookContext};

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// Extended context for API query hooks.
#[derive(Debug, Clone)]
pub struct ApiQueryHookContext {
    /// Base REPL context.
    pub repl: ReplHookContext,
    /// Number of messages sent in the query (set after build_messages).
    pub query_message_count: Option<usize>,
}

/// Configuration for an API query hook.
pub struct ApiQueryHookConfig<TResult: Send + Sync + 'static> {
    /// Name / source identifier for this query.
    pub name: String,
    /// Decide whether the hook should run for the given context.
    pub should_run: Box<
        dyn Fn(
                &ApiQueryHookContext,
            ) -> std::pin::Pin<Box<dyn std::future::Future<Output = bool> + Send>>
            + Send
            + Sync,
    >,
    /// Build the complete message list to send to the API.
    pub build_messages: Box<dyn Fn(&ApiQueryHookContext) -> Vec<serde_json::Value> + Send + Sync>,
    /// Optional system prompt override (defaults to context.system_prompt).
    pub system_prompt: Option<String>,
    /// Whether to use tools from context (defaults to true).
    pub use_tools: bool,
    /// Parse the model's text response into a typed result.
    pub parse_response: Box<dyn Fn(&str, &ApiQueryHookContext) -> TResult + Send + Sync>,
    /// Log the result (success or error).
    pub log_result: Box<dyn Fn(&ApiQueryResult<TResult>, &ApiQueryHookContext) + Send + Sync>,
    /// Get the model identifier (lazy-loaded).
    pub get_model: Box<dyn Fn(&ApiQueryHookContext) -> String + Send + Sync>,
}

/// Result of an API query hook invocation.
#[derive(Debug)]
pub enum ApiQueryResult<TResult> {
    Success {
        query_name: String,
        result: TResult,
        message_id: String,
        model: String,
        uuid: String,
    },
    Error {
        query_name: String,
        error: String,
        uuid: String,
    },
}

// ---------------------------------------------------------------------------
// Model querier trait
// ---------------------------------------------------------------------------

/// Abstraction over the model query mechanism for API query hooks.
///
/// Production implementations call the cloud API. Tests inject a stub.
#[async_trait::async_trait]
pub trait ApiModelQuerier: Send + Sync {
    /// Query the model without streaming. Returns the raw text content.
    async fn query(
        &self,
        system_prompt: &str,
        messages: &[serde_json::Value],
        model: &str,
        use_tools: bool,
    ) -> Result<(String, String), String>;
}

// ---------------------------------------------------------------------------
// Factory
// ---------------------------------------------------------------------------

/// Create a post-sampling hook that queries the model and parses the response.
///
/// The returned hook can be registered via [`register_post_sampling_hook`].
pub fn create_api_query_hook<TResult: Send + Sync + 'static>(
    config: ApiQueryHookConfig<TResult>,
    querier: Arc<dyn ApiModelQuerier>,
) -> PostSamplingHookFn {
    // Wrap config in Arc so the Fn closure can clone the Arc each invocation
    // instead of moving boxed fields into the async block.
    let config = Arc::new(config);

    Arc::new(move |repl_ctx: &ReplHookContext| {
        let repl_ctx_owned = repl_ctx.clone();
        let config = Arc::clone(&config);
        let querier = Arc::clone(&querier);

        Box::pin(async move {
            let mut context = ApiQueryHookContext {
                repl: repl_ctx_owned,
                query_message_count: None,
            };

            let should_run = (config.should_run)(&context).await;
            if !should_run {
                return;
            }

            let uuid = Uuid::new_v4().to_string();

            let messages = (config.build_messages)(&context);
            context.query_message_count = Some(messages.len());

            let sys_prompt = config
                .system_prompt
                .as_deref()
                .unwrap_or(&context.repl.system_prompt);

            let model = (config.get_model)(&context);

            match querier
                .query(sys_prompt, &messages, &model, config.use_tools)
                .await
            {
                Ok((content, message_id)) => {
                    let trimmed = content.trim();
                    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        (config.parse_response)(trimmed, &context)
                    })) {
                        Ok(result) => {
                            (config.log_result)(
                                &ApiQueryResult::Success {
                                    query_name: config.name.clone(),
                                    result,
                                    message_id,
                                    model,
                                    uuid,
                                },
                                &context,
                            );
                        }
                        Err(e) => {
                            (config.log_result)(
                                &ApiQueryResult::Error {
                                    query_name: config.name.clone(),
                                    error: format!("parse_response panicked: {:?}", e),
                                    uuid,
                                },
                                &context,
                            );
                        }
                    }
                }
                Err(e) => {
                    tracing::error!("API query hook error: {}", e);
                }
            }
        })
    })
}
