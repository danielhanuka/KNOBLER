//! KNOBLER Model Context Protocol (MCP) client and policy-gated MCP server.
//!
//! Pinned to the MCP specification revisions verified on 2026-12-06:
//! - Primary: `2026-07-28` (stateless core with `server/discover` and per-request `_meta`)
//! - Compatibility: `2025-11-25` (stateful stdio `initialize` + `notifications/initialized`)

pub mod client;
pub mod policy;
pub mod protocol;
pub mod server;

pub const NAME: &str = "knobler-mcp";

pub use client::{ClientError, ConnectorStatus, McpClient, StdioTransport, StreamTransport, TaintedToolOutput, Transport};
pub use policy::{PolicyCheckOutcome, PolicyConfig, PolicyGate, decision_labels, hebrew_denial_message, parse_capability, parse_hex_hash};
pub use protocol::{
    COMPAT_PROTOCOL_VERSION, CallToolResult, DiscoverResult, ERR_INTERNAL, ERR_INVALID_PARAMS,
    ERR_INVALID_REQUEST, ERR_METHOD_NOT_FOUND, ERR_NOT_AUTHORIZED, ERR_NOT_INITIALIZED,
    ERR_PARSE, ERR_POLICY_DENIED, ERR_UNSUPPORTED_PROTOCOL_VERSION, InitializeResult,
    META_CLIENT_CAPABILITIES, META_CLIENT_INFO, META_KNOBLER_TAINTED, META_PROTOCOL_VERSION,
    META_SERVER_INFO, PINNED_PROTOCOL_VERSION, PeerInfo, ProtocolMode, RequestId, RpcError,
    RpcRequest, RpcResponse, SUPPORTED_PROTOCOL_VERSIONS, ToolAnnotations, ToolContent,
    ToolDefinition, is_supported_protocol_version, object_schema,
};
pub use server::{McpServer, RegisteredTool, ToolContext};
