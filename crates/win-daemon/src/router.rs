//! Command dispatch table for `anclav-daemon`.
//!
//! Designed so a single macro over `apps/desktop/src/commands.rs` can register
//! every desktop command once, keeping macOS, Linux, and Windows 100% aligned.

use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use anclav_win_bridge::{RpcError, RpcRequest};
use serde_json::{Value, json};

pub type RpcFuture = Pin<Box<dyn Future<Output = Result<Value, RpcError>> + Send>>;
pub type RpcHandlerFn = Arc<dyn Fn(RpcRequest) -> RpcFuture + Send + Sync>;

/// Thread-safe registry mapping Tauri command names to async handlers.
#[derive(Default)]
pub struct RpcRouter {
    handlers: HashMap<String, RpcHandlerFn>,
}

impl fmt::Debug for RpcRouter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RpcRouter")
            .field("command_count", &self.handlers.len())
            .finish()
    }
}

impl RpcRouter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers an async command handler under `command`.
    pub fn register<F, Fut>(&mut self, command: impl Into<String>, f: F) -> &mut Self
    where
        F: Fn(RpcRequest) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Value, RpcError>> + Send + 'static,
    {
        self.handlers
            .insert(command.into(), Arc::new(move |req| Box::pin(f(req))));
        self
    }

    /// Returns whether `command` is registered.
    pub fn contains(&self, command: &str) -> bool {
        self.handlers.contains_key(command)
    }

    /// Dispatches `req` to its registered handler or returns a structured `unknown_command` error.
    pub async fn dispatch(&self, req: RpcRequest) -> Result<Value, RpcError> {
        let Some(handler) = self.handlers.get(&req.command) else {
            return Err(RpcError {
                kind: "failed".into(),
                code: "unknown_command".into(),
                params: json!({ "command": req.command }),
            });
        };
        handler(req).await
    }
}
