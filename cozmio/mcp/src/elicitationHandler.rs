//! MCP elicitation handler.
//!
//! Manages the lifecycle of MCP elicitation requests: receiving them from servers,
//! running hooks, queuing them for user interaction, and processing responses.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::{mpsc, oneshot};
use tracing::{debug, error};

/// Configuration for the waiting state shown after the user opens a URL.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ElicitationWaitingState {
    /// Button label, e.g. "Retry now" or "Skip confirmation".
    pub action_label: String,
    /// Whether to show a visible Cancel button (e.g. for error-based retry flow).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_cancel: Option<bool>,
}

/// The action a user took in response to an elicitation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ElicitationAction {
    Accept,
    Decline,
    Cancel,
}

/// Result of an elicitation request.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ElicitResult {
    pub action: ElicitationAction,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<Value>,
}

/// Parameters for an elicitation request.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ElicitRequestParams {
    pub mode: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elicitation_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requested_schema: Option<Value>,
}

/// An elicitation request event, queued for user interaction.
#[derive(Debug)]
pub struct ElicitationRequestEvent {
    pub server_name: String,
    /// The JSON-RPC request ID, unique per server connection.
    pub request_id: Value,
    pub params: ElicitRequestParams,
    /// Sender to resolve the elicitation with a result.
    pub respond_tx: oneshot::Sender<ElicitResult>,
    /// For URL elicitations: shown after user opens the browser.
    pub waiting_state: Option<ElicitationWaitingState>,
    /// Whether the server has confirmed completion (URL mode).
    pub completed: bool,
}

/// Dismissal action for the waiting phase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WaitingDismissAction {
    Dismiss,
    Retry,
    Cancel,
}

/// Elicitation manager that handles incoming requests and their responses.
pub struct ElicitationHandler {
    /// Queue of pending elicitation requests awaiting user interaction.
    queue: Vec<ElicitationRequestEvent>,
    /// Callback for sending notifications (replaces executeNotificationHooks).
    notification_sender: mpsc::Sender<NotificationMessage>,
}

/// A notification message emitted during elicitation handling.
#[derive(Debug, Clone)]
pub struct NotificationMessage {
    pub message: String,
    pub notification_type: String,
}

/// Hook result for pre-elicitation hooks.
#[derive(Debug)]
struct ElicitationHookResult {
    response: Option<ElicitResult>,
    blocking_error: bool,
}

/// Hook result for post-elicitation hooks.
#[derive(Debug)]
struct ElicitationResultHookResult {
    response: Option<ElicitResult>,
    blocking_error: bool,
}

/// Callback type for running elicitation hooks.
pub type ElicitationHookFn = Box<
    dyn Fn(
            String,
            ElicitRequestParams,
        )
            -> std::pin::Pin<Box<dyn std::future::Future<Output = ElicitationHookResult> + Send>>
        + Send
        + Sync,
>;

/// Callback type for running elicitation result hooks.
pub type ElicitationResultHookFn = Box<
    dyn Fn(
            String,
            ElicitResult,
            Option<String>,
            Option<String>,
        ) -> std::pin::Pin<
            Box<dyn std::future::Future<Output = ElicitationResultHookResult> + Send>,
        > + Send
        + Sync,
>;

impl ElicitationHandler {
    pub fn new(notification_sender: mpsc::Sender<NotificationMessage>) -> Self {
        Self {
            queue: Vec::new(),
            notification_sender,
        }
    }

    /// Handle an incoming elicitation request from an MCP server.
    ///
    /// Returns a oneshot receiver that the caller should await to get the
    /// user's response. The request is also queued for UI presentation.
    pub async fn handle_request(
        &mut self,
        server_name: String,
        request_id: Value,
        params: ElicitRequestParams,
    ) -> oneshot::Receiver<ElicitResult> {
        let (respond_tx, respond_rx) = oneshot::channel();

        let waiting_state = if params.mode == "url" {
            Some(ElicitationWaitingState {
                action_label: "Skip confirmation".to_string(),
                show_cancel: None,
            })
        } else {
            None
        };

        debug!(
            server_name = %server_name,
            "Received elicitation request"
        );

        let event = ElicitationRequestEvent {
            server_name: server_name.clone(),
            request_id,
            params,
            respond_tx,
            waiting_state,
            completed: false,
        };

        self.queue.push(event);
        respond_rx
    }

    /// Mark an elicitation as completed (URL mode completion notification).
    pub fn mark_completed(&mut self, server_name: &str, elicitation_id: &str) -> bool {
        let idx = self.find_elicitation_in_queue(server_name, elicitation_id);
        if let Some(i) = idx {
            self.queue[i].completed = true;
            true
        } else {
            debug!(
                server_name = %server_name,
                elicitation_id = %elicitation_id,
                "Ignoring completion notification for unknown elicitation"
            );
            false
        }
    }

    /// Find a queued URL elicitation by server name and elicitationId.
    fn find_elicitation_in_queue(&self, server_name: &str, elicitation_id: &str) -> Option<usize> {
        self.queue.iter().position(|e| {
            e.server_name == server_name
                && e.params.mode == "url"
                && e.params.elicitation_id.as_deref() == Some(elicitation_id)
        })
    }

    /// Get a reference to the current queue.
    pub fn queue(&self) -> &[ElicitationRequestEvent] {
        &self.queue
    }

    /// Remove a completed/cancelled elicitation from the queue.
    pub fn remove_from_queue(&mut self, index: usize) -> Option<ElicitationRequestEvent> {
        if index < self.queue.len() {
            Some(self.queue.remove(index))
        } else {
            None
        }
    }

    /// Send a notification message.
    pub async fn send_notification(&self, message: String, notification_type: String) {
        let msg = NotificationMessage {
            message,
            notification_type,
        };
        if self.notification_sender.send(msg).await.is_err() {
            error!("Failed to send elicitation notification: channel closed");
        }
    }
}

/// Determine the elicitation mode from params.
pub fn get_elicitation_mode(params: &ElicitRequestParams) -> &'static str {
    if params.mode == "url" {
        "url"
    } else {
        "form"
    }
}

/// Run post-elicitation result hooks and return the final result.
///
/// Hooks may override the action/content or block the response.
pub async fn run_elicitation_result_hooks(
    server_name: &str,
    result: ElicitResult,
    mode: Option<&str>,
    elicitation_id: Option<&str>,
    hook_fn: Option<&ElicitationResultHookFn>,
    notification_sender: &mpsc::Sender<NotificationMessage>,
) -> ElicitResult {
    if let Some(hook) = hook_fn {
        match hook(
            server_name.to_string(),
            result.clone(),
            mode.map(|m| m.to_string()),
            elicitation_id.map(|id| id.to_string()),
        )
        .await
        {
            ElicitationResultHookResult {
                blocking_error: true,
                ..
            } => {
                let _ = notification_sender
                    .send(NotificationMessage {
                        message: format!(
                            "Elicitation response for server \"{}\": decline",
                            server_name
                        ),
                        notification_type: "elicitation_response".to_string(),
                    })
                    .await;
                return ElicitResult {
                    action: ElicitationAction::Decline,
                    content: None,
                };
            }
            ElicitationResultHookResult {
                response: Some(hook_result),
                ..
            } => {
                let final_result = ElicitResult {
                    action: hook_result.action,
                    content: hook_result.content.or(result.content),
                };
                let _ = notification_sender
                    .send(NotificationMessage {
                        message: format!(
                            "Elicitation response for server \"{}\": {:?}",
                            server_name, final_result.action
                        ),
                        notification_type: "elicitation_response".to_string(),
                    })
                    .await;
                return final_result;
            }
            ElicitationResultHookResult {
                response: None,
                blocking_error: false,
            } => {}
        }
    }

    // No hook override; fire notification with original result.
    let _ = notification_sender
        .send(NotificationMessage {
            message: format!(
                "Elicitation response for server \"{}\": {:?}",
                server_name, result.action
            ),
            notification_type: "elicitation_response".to_string(),
        })
        .await;

    result
}

/// Run pre-elicitation hooks. Returns Some(result) if the hook resolved the
/// elicitation, or None if it should proceed to the user.
pub async fn run_elication_hooks(
    server_name: &str,
    params: &ElicitRequestParams,
    hook_fn: Option<&ElicitationHookFn>,
) -> Option<ElicitResult> {
    if let Some(hook) = hook_fn {
        match hook(server_name.to_string(), params.clone()).await {
            ElicitationHookResult {
                blocking_error: true,
                ..
            } => {
                return Some(ElicitResult {
                    action: ElicitationAction::Decline,
                    content: None,
                });
            }
            ElicitationHookResult {
                response: Some(resp),
                ..
            } => {
                return Some(resp);
            }
            ElicitationHookResult {
                response: None,
                blocking_error: false,
            } => {}
        }
    }
    None
}
