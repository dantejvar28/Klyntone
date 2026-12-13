//! Newline-delimited JSON-RPC 2.0 MCP server loop.

use std::io::{BufRead, BufReader, BufWriter, Write};

use serde_json::{Value, json};

use crate::executor::{ExecutorError, ToolExecutor};
use crate::protocol::{
    CallToolParams, CallToolResult, ContentBlock, ERR_INTERNAL_ERROR, ERR_INVALID_PARAMS,
    ERR_INVALID_REQUEST, ERR_METHOD_NOT_FOUND, ERR_PARSE_ERROR, InitializeParams, InitializeResult,
    JSONRPC_VERSION, JsonRpcRequest, JsonRpcResponse, McpTool, ServerCapabilities, ServerInfo,
    ToolsCapability, ToolsListResult, negotiate_protocol_version,
};

/// MCP server dispatching `initialize`, `ping`, `tools/list`, and `tools/call`
/// to any [`ToolExecutor`] implementation.
#[derive(Debug)]
pub struct McpServer<E: ToolExecutor> {
    executor: E,
    server_name: String,
    server_version: String,
}

impl<E: ToolExecutor> McpServer<E> {
    /// Creates a new MCP server using the crate's name and version.
    pub fn new(executor: E) -> Self {
        Self {
            executor,
            server_name: env!("CARGO_PKG_NAME").to_string(),
            server_version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }

    /// Overrides the `serverInfo` reported during `initialize`.
    pub fn with_server_info(
        executor: E,
        name: impl Into<String>,
        version: impl Into<String>,
    ) -> Self {
        Self {
            executor,
            server_name: name.into(),
            server_version: version.into(),
        }
    }

    pub fn executor(&self) -> &E {
        &self.executor
    }

    pub fn executor_mut(&mut self) -> &mut E {
        &mut self.executor
    }

    /// Reads newline-delimited JSON-RPC messages from `reader` and writes
    /// single-line JSON responses to `writer` until EOF.
    pub fn run<R: BufRead, W: Write>(&mut self, reader: R, mut writer: W) -> std::io::Result<()> {
        for line_result in reader.lines() {
            let line = line_result?;
            if line.trim().is_empty() {
                continue;
            }
            if let Some(response_json) = self.handle_line(&line) {
                writer.write_all(response_json.as_bytes())?;
                writer.write_all(b"\n")?;
                writer.flush()?;
            }
        }
        Ok(())
    }

    /// Runs the MCP server over process `stdin` and `stdout`.
    pub fn run_stdio(&mut self) -> std::io::Result<()> {
        let stdin = std::io::stdin();
        let stdout = std::io::stdout();
        let reader = BufReader::new(stdin.lock());
        let writer = BufWriter::new(stdout.lock());
        self.run(reader, writer)
    }

    /// Processes a single JSON-RPC 2.0 message line.
    ///
    /// Returns `None` for notifications (requests without `id`) and blank lines,
    /// or `Some(serialized_json)` for requests/errors that require a reply.
    pub fn handle_line(&mut self, line: &str) -> Option<String> {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return None;
        }

        let req: JsonRpcRequest = match serde_json::from_str(trimmed) {
            Ok(req) => req,
            Err(err) => {
                let resp = JsonRpcResponse::err(
                    Value::Null,
                    ERR_PARSE_ERROR,
                    format!("invalid JSON: {err}"),
                );
                return serde_json::to_string(&resp).ok();
            }
        };

        self.handle_request(req)
            .and_then(|resp| serde_json::to_string(&resp).ok())
    }

    /// Processes a parsed [`JsonRpcRequest`] and optionally returns a response.
    pub fn handle_request(&mut self, req: JsonRpcRequest) -> Option<JsonRpcResponse> {
        let is_notification = req.id.is_none();

        if req.jsonrpc != JSONRPC_VERSION {
            let id = req.id?;
            return Some(JsonRpcResponse::err(
                id,
                ERR_INVALID_REQUEST,
                format!("unsupported jsonrpc version '{}'", req.jsonrpc),
            ));
        }

        if is_notification {
            match req.method.as_str() {
                "notifications/initialized" | "initialized" => {
                    tracing::debug!("MCP client initialized");
                }
                "notifications/cancelled" => {
                    tracing::debug!("MCP client cancelled notification");
                }
                other => {
                    tracing::debug!(method = other, "ignoring unknown MCP notification");
                }
            }
            return None;
        }

        let id = req.id.expect("checked non-notification");
        let response = match req.method.as_str() {
            "initialize" => self.handle_initialize(id, req.params),
            "ping" => JsonRpcResponse::ok(id, json!({})),
            "tools/list" => self.handle_tools_list(id),
            "tools/call" => self.handle_tools_call(id, req.params),
            other => JsonRpcResponse::err(
                id,
                ERR_METHOD_NOT_FOUND,
                format!("method not found: {other}"),
            ),
        };
        Some(response)
    }

    fn handle_initialize(&self, id: Value, params: Option<Value>) -> JsonRpcResponse {
        let parsed: InitializeParams = match params {
            None | Some(Value::Null) => InitializeParams::default(),
            Some(val) => match serde_json::from_value(val) {
                Ok(p) => p,
                Err(err) => {
                    return JsonRpcResponse::err(
                        id,
                        ERR_INVALID_PARAMS,
                        format!("invalid initialize params: {err}"),
                    );
                }
            },
        };

        let protocol_version =
            negotiate_protocol_version(parsed.protocol_version.as_deref()).to_string();
        let result = InitializeResult {
            protocol_version,
            capabilities: ServerCapabilities {
                tools: ToolsCapability {
                    list_changed: false,
                },
            },
            server_info: ServerInfo {
                name: self.server_name.clone(),
                version: self.server_version.clone(),
            },
        };
        match serde_json::to_value(result) {
            Ok(val) => JsonRpcResponse::ok(id, val),
            Err(err) => JsonRpcResponse::err(id, ERR_INTERNAL_ERROR, err.to_string()),
        }
    }

    fn handle_tools_list(&mut self, id: Value) -> JsonRpcResponse {
        match self.executor.list_tools() {
            Ok(defs) => {
                let tools: Vec<McpTool> = defs.into_iter().map(McpTool::from).collect();
                let result = ToolsListResult { tools };
                match serde_json::to_value(result) {
                    Ok(val) => JsonRpcResponse::ok(id, val),
                    Err(err) => JsonRpcResponse::err(id, ERR_INTERNAL_ERROR, err.to_string()),
                }
            }
            Err(err) => JsonRpcResponse::err(id, ERR_INTERNAL_ERROR, err.to_string()),
        }
    }

    fn handle_tools_call(&mut self, id: Value, params: Option<Value>) -> JsonRpcResponse {
        let Some(params_val) = params else {
            return JsonRpcResponse::err(id, ERR_INVALID_PARAMS, "missing params for tools/call");
        };
        let call: CallToolParams = match serde_json::from_value(params_val) {
            Ok(c) => c,
            Err(err) => {
                return JsonRpcResponse::err(
                    id,
                    ERR_INVALID_PARAMS,
                    format!("invalid tools/call params: {err}"),
                );
            }
        };
        if call.name.trim().is_empty() {
            return JsonRpcResponse::err(id, ERR_INVALID_PARAMS, "tool name must not be empty");
        }

        let args = match call.arguments {
            None | Some(Value::Null) => Value::Object(serde_json::Map::new()),
            Some(obj @ Value::Object(_)) => obj,
            Some(_) => {
                return JsonRpcResponse::err(
                    id,
                    ERR_INVALID_PARAMS,
                    "tools/call 'arguments' must be a JSON object",
                );
            }
        };

        let result = match self.executor.call_tool(&call.name, args) {
            Ok(output) => {
                let text =
                    serde_json::to_string_pretty(&output).unwrap_or_else(|_| output.to_string());
                CallToolResult {
                    content: vec![ContentBlock::Text { text }],
                    is_error: false,
                }
            }
            Err(ExecutorError::Tool(err)) => CallToolResult {
                content: vec![ContentBlock::Text {
                    text: err.to_string(),
                }],
                is_error: true,
            },
            Err(ExecutorError::RemoteTool(msg)) => CallToolResult {
                content: vec![ContentBlock::Text { text: msg }],
                is_error: true,
            },
            Err(err) => {
                return JsonRpcResponse::err(id, ERR_INTERNAL_ERROR, err.to_string());
            }
        };

        match serde_json::to_value(result) {
            Ok(val) => JsonRpcResponse::ok(id, val),
            Err(err) => JsonRpcResponse::err(id, ERR_INTERNAL_ERROR, err.to_string()),
        }
    }
}
