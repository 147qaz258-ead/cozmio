//! MCP (Model Context Protocol) client integration.
//!
//! Connects to MCP servers, discovers tools/resources, and wraps them
//! as native tools available to the agent.

// --- Types & config ---
#[path = "types.rs"]
pub mod types;

#[path = "config.rs"]
pub mod config;

#[path = "config_dedup.rs"]
pub mod config_dedup;

#[path = "normalization.rs"]
pub mod normalization;

#[path = "envExpansion.rs"]
pub mod env_expansion;

#[path = "headersHelper.rs"]
pub mod headers_helper;

#[path = "mcpStringUtils.rs"]
pub mod mcp_string_utils;

#[path = "utils.rs"]
pub mod utils;

#[path = "officialRegistry.rs"]
pub mod official_registry;

#[path = "oauthPort.rs"]
pub mod oauth_port;

// --- Client ---
#[path = "client.rs"]
pub mod client;

#[path = "client_auth_cache.rs"]
pub mod client_auth_cache;

#[path = "client_constants.rs"]
pub mod client_constants;

#[path = "client_errors.rs"]
pub mod client_errors;

#[path = "client_fetch.rs"]
pub mod client_fetch;

#[path = "transport.rs"]
pub mod transport;

#[path = "InProcessTransport.rs"]
pub mod in_process_transport;

#[path = "SdkControlTransport.rs"]
pub mod sdk_control_transport;

#[path = "vscodeSdkMcp.rs"]
pub mod vscode_sdk_mcp;

#[path = "claudeai.rs"]
pub mod claudeai;

// --- Auth ---
#[path = "auth.rs"]
pub mod auth;

#[path = "auth_types.rs"]
pub mod auth_types;

#[path = "auth_storage.rs"]
pub mod auth_storage;

#[path = "secure_storage_adapter.rs"]
pub mod secure_storage_adapter;

#[path = "auth_discovery.rs"]
pub mod auth_discovery;

#[path = "auth_refresh.rs"]
pub mod auth_refresh;

// --- XAA ---
#[path = "xaa.rs"]
pub mod xaa;

#[path = "xaa_exchange.rs"]
pub mod xaa_exchange;

#[path = "xaa_idp_login.rs"]
pub mod xaa_idp_login;

#[path = "xaaIdpLogin.rs"]
pub mod xaa_idp_login_legacy;

#[path = "xaaIdpDiscovery.rs"]
pub mod xaa_idp_discovery_legacy;

#[path = "xaa_idp_discovery.rs"]
pub mod xaa_idp_discovery;

// --- Channels ---
#[path = "channelAllowlist.rs"]
pub mod channel_allowlist;

#[path = "channelNotification.rs"]
pub mod channel_notification;

#[path = "channelPermissions.rs"]
pub mod channel_permissions;

// --- Connection manager ---
#[path = "useManageMCPConnections.rs"]
pub mod connection_manager;

#[path = "elicitationHandler.rs"]
pub mod elicitation_handler;

#[path = "mcpConnectionEffects.rs"]
pub mod connection_effects;

#[path = "mcpConnectionState.rs"]
pub mod connection_state;
