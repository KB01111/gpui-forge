//! GPUI Forge MCP server crate.
//!
//! The library exposes [`McpServer`] and [`serve_stdio`]; the `forge-mcp`
//! binary is a thin CLI around them.

pub mod server;

pub use server::{
    serve_stdio, JsonRpcError, JsonRpcRequest, JsonRpcResponse, McpServer, PROTOCOL_VERSION,
    SERVER_NAME,
};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
