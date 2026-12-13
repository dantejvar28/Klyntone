//! Extensible tool definition and dispatch registry.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::context::ToolContext;
use crate::error::{ToolError, ToolResult};
use crate::tools;

/// Metadata and JSON Schema describing an agent-callable tool.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
    pub mutating: bool,
}

/// Trait implemented by any tool registered in [`ToolRegistry`].
///
/// Future phases (audio analyzer, plugin host, automation) implement or wrap
/// handlers using this trait without changing the registry dispatch logic.
pub trait ToolHandler: Send + Sync {
    fn definition(&self) -> ToolDefinition;
    fn execute(
        &self,
        args: serde_json::Value,
        ctx: &mut ToolContext,
    ) -> ToolResult<serde_json::Value>;
}

/// Function-pointer-backed [`ToolHandler`] for concise module registration.
pub struct FnTool {
    definition: ToolDefinition,
    handler: fn(serde_json::Value, &mut ToolContext) -> ToolResult<serde_json::Value>,
}

impl FnTool {
    pub fn new(
        definition: ToolDefinition,
        handler: fn(serde_json::Value, &mut ToolContext) -> ToolResult<serde_json::Value>,
    ) -> Self {
        Self {
            definition,
            handler,
        }
    }
}

impl ToolHandler for FnTool {
    fn definition(&self) -> ToolDefinition {
        self.definition.clone()
    }

    fn execute(
        &self,
        args: serde_json::Value,
        ctx: &mut ToolContext,
    ) -> ToolResult<serde_json::Value> {
        (self.handler)(args, ctx)
    }
}

/// Registry holding all active tools and dispatching executions by name.
pub struct ToolRegistry {
    handlers: Vec<Box<dyn ToolHandler>>,
    definitions: Vec<ToolDefinition>,
    index_by_name: HashMap<String, usize>,
}

impl std::fmt::Debug for ToolRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToolRegistry")
            .field("tool_count", &self.definitions.len())
            .finish()
    }
}

impl Default for ToolRegistry {
    fn default() -> Self {
        Self::with_default_tools()
    }
}

impl ToolRegistry {
    /// Creates an empty registry with no tools registered.
    pub fn new() -> Self {
        Self {
            handlers: Vec::new(),
            definitions: Vec::new(),
            index_by_name: HashMap::new(),
        }
    }

    /// Creates a registry pre-populated with all built-in tools.
    pub fn with_default_tools() -> Self {
        let mut registry = Self::new();
        tools::register_phase1_tools(&mut registry);
        tools::register_phase2_tools(&mut registry);
        tools::register_phase3_tools(&mut registry);
        registry
    }

    /// Registers a [`ToolHandler`] instance. Replaces any existing handler with
    /// the same tool name.
    pub fn register(&mut self, handler: Box<dyn ToolHandler>) {
        let def = handler.definition();
        if let Some(&idx) = self.index_by_name.get(&def.name) {
            self.handlers[idx] = handler;
            self.definitions[idx] = def;
        } else {
            let idx = self.handlers.len();
            self.index_by_name.insert(def.name.clone(), idx);
            self.definitions.push(def);
            self.handlers.push(handler);
        }
    }

    /// Convenience helper to register a plain function handler with its definition.
    pub fn register_fn(
        &mut self,
        name: impl Into<String>,
        description: impl Into<String>,
        input_schema: serde_json::Value,
        mutating: bool,
        handler: fn(serde_json::Value, &mut ToolContext) -> ToolResult<serde_json::Value>,
    ) {
        let def = ToolDefinition {
            name: name.into(),
            description: description.into(),
            input_schema,
            mutating,
        };
        self.register(Box::new(FnTool::new(def, handler)));
    }

    /// Returns definitions for all registered tools in registration order.
    pub fn list_tools(&self) -> Vec<ToolDefinition> {
        self.definitions.clone()
    }

    /// Looks up a single tool definition by name.
    pub fn get_tool(&self, name: &str) -> Option<&ToolDefinition> {
        self.index_by_name
            .get(name)
            .and_then(|&idx| self.definitions.get(idx))
    }

    /// Dispatches a tool call by `name`, validating and executing against `ctx`.
    pub fn execute(
        &self,
        name: &str,
        args: serde_json::Value,
        ctx: &mut ToolContext,
    ) -> Result<serde_json::Value, ToolError> {
        let Some(&idx) = self.index_by_name.get(name) else {
            return Err(ToolError::UnknownTool(name.to_string()));
        };
        let normalized_args = if args.is_null() {
            serde_json::Value::Object(serde_json::Map::new())
        } else {
            args
        };
        self.handlers[idx].execute(normalized_args, ctx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use klyntone_core::Project;
    use serde_json::json;

    #[test]
    fn custom_tool_registration_and_override_work() {
        let mut reg = ToolRegistry::new();
        assert!(reg.list_tools().is_empty());

        reg.register_fn(
            "custom_ping",
            "First version",
            json!({ "type": "object", "properties": {} }),
            false,
            |_args, _ctx| Ok(json!({ "v": 1 })),
        );
        reg.register_fn(
            "custom_ping",
            "Second version",
            json!({ "type": "object", "properties": {} }),
            false,
            |_args, _ctx| Ok(json!({ "v": 2 })),
        );

        assert_eq!(reg.list_tools().len(), 1);
        assert_eq!(
            reg.get_tool("custom_ping").unwrap().description,
            "Second version"
        );

        let mut ctx = ToolContext::new(Project::new("test", 48_000));
        let out = reg
            .execute("custom_ping", serde_json::Value::Null, &mut ctx)
            .unwrap();
        assert_eq!(out["v"], 2);
    }
}
