use crate::{
    Host, Operation, Permission, ToolCall, ToolSpec, ToolStatus, routing::{BrowserScope, SurfaceScope},
    tool_result::{ToolFailure, request_approval},
};
use process_wrap::tokio::CommandWrap;
use rmcp::{
    RoleClient, ServiceExt,
    model::{CallToolRequestParams, CallToolResult, PaginatedRequestParams},
    service::{ClientInitializeError, RunningService, ServiceError},
    transport::{
        StreamableHttpClientTransport, TokioChildProcess,
        streamable_http_client::StreamableHttpClientTransportConfig,
    },
};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::PathBuf,
    process::Stdio,
    time::Duration,
};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

const MCP_TOOLS: &str = "mcp_tools";
const MCP_CALL: &str = "mcp_call";

#[derive(Default)]
pub struct Extensions {
    pub skills: Vec<Skill>,
    pub allow_skill_proposals: bool,
    pub personal_skill_revisions: HashMap<String, String>,
    pub servers: Vec<McpServer>,
    pub disabled_tools: BTreeMap<String, std::collections::BTreeSet<String>>,
    pub capabilities: Vec<crate::Capability>,
    pub seen_connector_suggestions: HashSet<String>,
    pub history_reference_off: bool,
    pub source_routing: bool,
    pub public_research_time: Option<chrono::DateTime<chrono::FixedOffset>>,
    pub defer_builtin_tools: bool,
    pub web_search: Option<crate::WebSearch>,
    pub web_search_pinned: bool,
    pub web_search_disabled: bool,
    pub selected_skill: Option<String>,
    pub local_agents: Vec<LocalAgent>,
    pub selected_agent: Option<String>,
    pub revision: CancellationToken,
    pub chat_only: bool,
    pub stream_estimates: bool,
    pub background: bool,
    pub recovery_directory: Option<PathBuf>,
    pub code_journal: Option<(PathBuf, String)>,
    pub resume_code_journal: bool,
    /// Previous journal identity, only supplied after a one-shot transfer approval.
    pub approved_journal_source: Option<String>,
    pub fresh_code_context: bool,
    pub auto_code_context: bool,
    pub verify_code_completion: bool,
    pub personal_context: String,
    pub design: bool,
    pub output: Option<crate::OutputChoice>,
    pub artifact_workspace: Option<crate::Workspace>,
    pub project_guidance: String,
    /// Manual project notes and their display budget. Resolve conflicts before clipping.
    pub project_notes: Option<(String, usize)>,
    pub project_references: String,
    pub linked_folders: HashMap<String, PathBuf>,
    pub project_files: HashMap<String, String>,
    pub worktree_reviews: Option<crate::ReviewStore>,
    pub attachments: Vec<crate::Attachment>,
    pub context_window: Option<u32>,
    pub context_checkpoint: Option<crate::ContextCheckpoint>,
    pub workspace_history_start: usize,
    pub steering: Option<tokio::sync::mpsc::Receiver<crate::SteeringInput>>,
}

pub struct LocalAgent {
    pub id: String,
    pub name: String,
    pub instructions: String,
    pub read_files: bool,
}

pub struct Skill {
    pub id: String,
    pub description: String,
    pub instructions: String,
    pub workflow: crate::SkillWorkflow,
}

pub struct McpServer {
    pub id: String,
    pub root: PathBuf,
    pub transport: McpTransport,
}

pub type McpBearer = Box<dyn Fn() -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<String, String>> + Send>> + Send + Sync>;

pub enum McpTransport {
    OAuth { url: String, bearer: McpBearer },
    Stdio {
        command: String,
        args: Vec<String>,
        env: BTreeMap<String, String>,
    },
    Http {
        url: String,
        headers: BTreeMap<String, String>,
    },
}

impl Extensions {
    pub(crate) fn configure(
        &self,
        system: &mut String,
        tools: &mut Vec<ToolSpec>,
        plan: bool,
        result_routing: bool,
    ) -> Result<(), String> {
        if self.revision.is_cancelled() {
            if self.selected_skill.is_some() {
                return Err("The selected skill is no longer available.".into());
            }
            return Ok(());
        }
        let staged_available = result_routing && !self.chat_only && !plan;
        let skills: Vec<_> = self.skills.iter().filter(|skill| {
            staged_available || self.allow_skill_proposals || skill.workflow.formats().is_empty()
        }).collect();
        if !self.chat_only && !skills.is_empty() {
            tools.push(crate::skill_workflow::read_spec(self.allow_skill_proposals));
            system.push_str("\nUse read_skill when a skill matches the task. Available skills:\n");
            for skill in &skills {
                let owner = if self.personal_skill_revisions.contains_key(&skill.id) { ", personal" } else { "" };
                system.push_str(&format!("- {} [{}{}]: {}\n", skill.id, skill.workflow.phase(), owner, skill.description));
            }
        }
        if staged_available && skills.iter().any(|skill| !skill.workflow.formats().is_empty()) {
            system.push_str(concat!(
                "\nFor a staged skill, use route_result with the requested format. ",
                "If the route returns a skill, call the preparation tool named by the route, then read_skill with that same route_id and exact skill ID. ",
                "For assembly, collect the required material first. Data already supplied by the user is enough when it covers the task. ",
                "For after_outline, register only the section headings before researching or drafting the body. ",
                "Use the disclosed writer or an available editor after reading the skill. A loaded skill does not provide an editor on its own."
            ));
        }
        if let Some(id) = &self.selected_skill {
            let skill = self.skills.iter().find(|skill| &skill.id == id).ok_or(
                "The selected skill is no longer available. Clear it or enable its plugin.",
            )?;
            if skill.workflow.formats().is_empty() {
                system.push_str(&format!("\nThe user selected skill {id}. Follow its guidance within your tool permissions.\n<skill>\n{}\n</skill>\n", skill.instructions));
            } else if staged_available {
                system.push_str(&format!("\nThe user selected staged skill {id}, for {}. Use it when the result matches one of these formats.", skill.workflow.formats().join(", ")));
            } else {
                system.push_str("\nThe selected editor skill requires result tools. Explain this if the task needs the skill.");
            }
        }
        if !self.chat_only && !plan && !self.servers.is_empty() {
            let mut list_required = vec!["server"];
            let mut call_required = vec!["server", "name", "arguments"];
            if self.source_routing {
                list_required.push("route_id");
                call_required.push("route_id");
            }
            tools.extend([
                ToolSpec {
                    name: MCP_TOOLS, description: "List tool names and argument schemas for an enabled MCP server. Pass its exact server ID and optional next cursor.",
                    schema: json!({"type":"object","properties":{"route_id":{"type":"string"},"server":{"type":"string"},"cursor":{"type":"string"}},"required":list_required,"additionalProperties":false}),
                },
                ToolSpec {
                    name: MCP_CALL, description: "Request permission to call a specific tool on an enabled MCP server. Use the exact name and schema from mcp_tools.",
                    schema: json!({"type":"object","properties":{"route_id":{"type":"string"},"server":{"type":"string"},"name":{"type":"string"},"arguments":{"type":"object"}},"required":call_required,"additionalProperties":false}),
                },
            ]);
            system.push_str("\nUse mcp_tools to load the schema before calling an MCP tool. Within one user turn reuse the selected route and discovered schemas for the same operation and target. Route IDs expire at the next user input. For missing evidence select a fresh route_source, then use its adapter_id as server and its route_id for discovery and execution. Do not rediscover or repeat completed actions just to report them. Verify uncertain changes by reading the destination. If approval was declined, wait for new user instructions. Whenever you report an external action in a progress update or final answer, make the affected item a clickable Markdown link. Use the exact permalink returned by the tool, including a comment's URL fragment. If the service did not return a permalink, use an authorized read to retrieve it when available. Otherwise say which link the service did not supply and refer to the activity log. Never invent a URL or claim an unconfirmed action succeeded.");
        }
        Ok(())
    }
}

struct FileVersion {
    revision: String,
    target: String,
    route: (String, Option<String>),
    read: String,
    arguments: Map<String, Value>,
}

impl FileVersion {
    fn valid(data: &Value, target: &str) -> bool {
        data["conflict"] != true && data["success"] != false && data["ok"] != false
            && data["saved"] != false && (data["error"].is_null() || data["error"] == false)
            && ["destination", "path"].iter().all(|field|
                data.get(*field).is_none_or(|value|value.as_str() == Some(target)))
    }

    // A verification read must yield inspectable evidence. Some servers
    // return a JSON envelope in text, optionally alongside structuredContent.
    fn inspectable(result: &CallToolResult, target: &str) -> bool {
        if result.is_error == Some(true) || bounded_json(result).is_err() {
            return false;
        }
        let mut visible = false;
        let mut inspect = |data: &Value| {
            if !Self::valid(data, target) { return false; }
            visible |= match data {
                Value::Object(map) => map.iter().any(|(key, value)| {
                    !matches!(key.as_str(), "ok" | "success" | "saved" | "path" | "destination" | "error" | "conflict")
                        && !value.is_null()
                }),
                Value::Array(values) => !values.is_empty(),
                Value::String(text) => !text.trim().is_empty(),
                _ => false,
            };
            true
        };
        if let Some(data) = &result.structured_content && !inspect(data) {
            return false;
        }
        for block in &result.content {
            let Some(text) = block.as_text().map(|t| t.text.trim()).filter(|s| !s.is_empty()) else { continue };
            // Only object envelopes carry status/path metadata. Plain file
            // contents such as "42" or "false" must remain inspectable.
            let data = serde_json::from_str::<Value>(text).ok().filter(Value::is_object)
                .unwrap_or_else(|| Value::String(text.to_owned()));
            if !inspect(&data) { return false; }
        }
        visible
    }

    fn confirms(&self, result: &CallToolResult, expected: &Map<String, Value>) -> bool {
        !expected.is_empty() && Self::inspectable(result, &self.target)
            && result.structured_content.as_ref().is_some_and(|data|
                Self::valid(data, &self.target)
                && data["revision"].as_str().is_some_and(|s| !s.is_empty() && s != self.revision
                    && s.len() <= 512 && !s.chars().any(char::is_control))
                && expected.iter().all(|(k,v)| data.get(k) == Some(v)))
    }
}

#[test]
fn scalar_text_files_are_inspectable() {
    for text in ["42", "false", "0"] {
        let reply: CallToolResult = serde_json::from_value(json!({"content":[{"type":"text","text":text}]})).unwrap();
        assert!(FileVersion::inspectable(&reply, "/counter"));
    }
}

#[test]
fn negative_or_misdirected_receipts_never_supply_a_revision() {
    for value in [
        serde_json::json!({"success":false,"error":"stale","revision":"2","text":"draft"}),
        serde_json::json!({"ok":false,"revision":"2","text":"draft"}),
        serde_json::json!({"destination":"/other","revision":"2","text":"draft"}),
        serde_json::json!({"path":"/other","revision":"2","text":"draft"}),
    ] {
        assert!(!FileVersion::valid(&value, "/file"));
    }
}

struct DiscoveredTool {
    batch: usize,
    required: Vec<(String, Value)>,
}

fn accepts_input(kind: &Value, value: &Value) -> bool {
    if let Some(kinds) = kind.as_array() {
        return kinds.iter().any(|k| accepts_input(k, value));
    }
    match kind.as_str() {
        Some("string") => value.is_string(),
        Some("integer") => value.is_i64() || value.is_u64(),
        Some("number") => value.is_number(),
        Some("boolean") => value.is_boolean(),
        Some("object") => value.is_object(),
        Some("array") => value.is_array(),
        Some("null") => value.is_null(),
        _ => kind.is_null(), // No declared type.
    }
}

// Only accept file writers whose required inputs can actually be supplied
// through the permission-filtered object schema.
fn usable_writer(schema: &Map<String, Value>) -> bool {
    let Some(props) = schema.get("properties").and_then(Value::as_object) else { return false };
    if schema.get("type").is_some_and(|ty| ty != "object") { return false; }
    let Some(required) = schema.get("required") else { return true };
    let mut seen = HashSet::new();
    required.as_array().is_some_and(|fields| fields.iter().all(|field|
        field.as_str().is_some_and(|key| !key.trim().is_empty() && seen.insert(key)
            && props.get(key).is_some_and(|v| v.is_object() || v == true))))
}

#[test]
fn required_writer_fields_must_be_exposed_and_unique() {
    let mut schema = json!({"type":"object","properties":{"name":{"type":"string"}}});
    for fields in [json!(["absent"]), json!(["name","name"]), json!("name"), json!([null]), json!(null)] {
        schema["required"] = fields;
        assert!(!usable_writer(schema.as_object().unwrap()));
    }
    schema["required"] = json!(["name"]);
    assert!(usable_writer(schema.as_object().unwrap()));
}

struct DiscoveryPage {
    server: String,
    route: String,
    at: std::time::Instant,
    response: String,
}

#[derive(Default)]
pub(crate) struct ExtensionRuntime {
    last_page: Option<DiscoveryPage>,
    clients: HashMap<String, RunningService<RoleClient, ()>>,
    file_revisions: HashMap<(String, String), FileVersion>,
    file_conflicts: HashSet<(String, String)>,
    uncertain_calls: HashSet<(String, String)>,
    batch: usize,
    prepared: HashSet<((String, Option<String>), String)>,
    discovered_tools: HashMap<(String, Option<String>), HashMap<String, DiscoveredTool>>,
}

#[derive(Deserialize)]
struct ListRequest {
    route_id: Option<String>,
    server: String,
    cursor: Option<String>,
}

#[derive(Deserialize)]
struct CallRequest {
    route_id: Option<String>,
    server: String,
    name: String,
    arguments: Map<String, Value>,
}

impl ExtensionRuntime {
    pub(crate) fn begin_batch(&mut self) {
        self.batch += 1;
    }

    pub(crate) fn handles(name: &str) -> bool {
        matches!(name, crate::skill_workflow::READ | crate::skill_workflow::PREPARE | crate::skill_workflow::OUTLINE | MCP_TOOLS | MCP_CALL)
    }

    pub(crate) fn is_mcp(name: &str) -> bool {
        matches!(name, MCP_TOOLS | MCP_CALL)
    }

    async fn inventory(&mut self, extensions: &Extensions, messages: &[crate::Message], input: ListRequest, host: &impl Host,
        cancel: &CancellationToken, surface_scope: Option<&SurfaceScope<'_>>, awaiting_approval: &impl Fn(),
        target: Option<&str>) -> Result<String,ToolFailure> {
        let browser_scope = match surface_scope { Some(SurfaceScope::Browser(scope)) => Some(scope), _ => None };
        if let Some(scope) = browser_scope
            && !scope.tools.values().any(|operation| *operation == scope.operation)
        {
            return Err(ToolFailure::new(
                ToolStatus::Unavailable,
                "The browser adapter has no scoped tools for this operation. Use a configured adapter or hand the action to the user.",
            ));
        }
        // A fresh inventory invalidates schemas from all earlier pages.
        // Refill only from the current, permission-filtered discovery.
        let (mut remote, mut offset) = discovery_cursor(input.cursor).unwrap_or_default();
        let inventory = (input.server.clone(), surface_scope.and(input.route_id.clone()));
        if remote.is_none() && offset == 0 {
            self.discovered_tools.remove(&(input.server.clone(), surface_scope.and(input.route_id.clone())));
        }
        let client = self
            .client(extensions, &input.server, host, cancel, &awaiting_approval)
            .await?;

        let pagination = remote.clone()
            .map(|cursor| PaginatedRequestParams::default().with_cursor(Some(cursor)));
        let page = tokio::select! {
            biased;
            _ = interrupted(cancel, &extensions.revision) => return Err(ToolFailure::canceled()),
            result = discover(Duration::from_secs(15), || client.list_tools(pagination.clone())) => result,
        };
        let mut result = match page {
            Err(e) if remote.is_some() && e.detail.to_ascii_lowercase().contains("cursor") && !e.approval_declined => {
                self.discovered_tools.remove(&inventory);
                let client = self.client(extensions, &input.server, host, cancel, awaiting_approval).await?;
                remote = None;
                offset = 0;
                tokio::select! {
                    biased;
                    _ = interrupted(cancel, &extensions.revision) => return Err(ToolFailure::canceled()),
                    page = discover(Duration::from_secs(15), ||client.list_tools(None)) => page?,
                }
            }
            page => page?,
        };
        let profile = surface_scope.and_then(|_| self.clients.get(&input.server)?.peer_info())
            .and_then(|info| info.instructions.clone()).filter(|text| !text.trim().is_empty());
        let mut incompatible_writer = false;
        if let Some(SurfaceScope::FileConnector { binding, operation, verification, .. }) = surface_scope {
            let had_writer = *operation == Operation::Write && !verification
                && result.tools.iter().any(|tool| tool.name == binding.tool);
            result.tools.retain(|tool| {
                if *verification {
                    return binding.read_back.as_ref().is_some_and(|read| {
                        tool.name == read.tool
                            && tool.input_schema.get("properties").and_then(|props| props.get(&read.target_arg))
                                .is_some_and(|schema| schema["type"] == "string")
                    });
                }
                tool.name != binding.tool || (*operation == Operation::Write
                    && usable_writer(&tool.input_schema)
                    && binding.base64_arg.as_ref() != Some(&binding.destination_arg)
                    && binding.revision_arg.as_ref().is_none_or(|arg| {
                        binding.read_back.is_some() && !arg.is_empty() && arg != &binding.destination_arg
                            && Some(arg) != binding.base64_arg.as_ref()
                            && tool.input_schema.get("properties").and_then(|p| p.get(arg))
                                .is_some_and(|schema| schema["type"] == "string")
                    })
                    && binding.base64_arg.as_ref().is_none_or(|arg| crate::binary_transfer::compatible(&tool.input_schema, arg))
                    && tool.input_schema.get("properties").and_then(|p| p.get(&binding.destination_arg))
                        .is_some_and(|schema| schema["type"] == "string"))
            });
            incompatible_writer = had_writer && !result.tools.iter().any(|tool| tool.name == binding.tool);
        }
        if let Some(SurfaceScope::Native { operation, tools }) = surface_scope {
            result.tools.retain(|tool| tools.get(tool.name.as_ref()) == Some(operation));
        }
        if let Some(scope) = browser_scope {
            result.tools.retain(|tool| {
                scope.tools.get(tool.name.as_ref()) == Some(&scope.operation)
                    && ["url", "expected_origin"].iter().all(|field| {
                        tool.input_schema
                            .get("properties")
                            .and_then(|properties| properties.get(*field))
                            .is_some_and(|schema| schema["type"] == "string")
                    })
            });
        }
        if let Some(disabled) = extensions.disabled_tools.get(&input.server) {
            result.tools.retain(|tool| !disabled.contains(tool.name.as_ref()));
        }
        let mut receipt = serde_json::to_value(&result).map_err(|error| error.to_string())?;
        if let Some(SurfaceScope::FileConnector { binding, operation: Operation::Write, .. }) = surface_scope
            && let Some(arg) = &binding.base64_arg
            && let Some(tool) = receipt["tools"].as_array_mut().and_then(|tools|
                tools.iter_mut().find(|tool| tool["name"] == binding.tool))
        {
            crate::binary_transfer::expose_reference(&mut tool["inputSchema"], arg);
        }
        if incompatible_writer {
            // A configured alternative is not authority to redirect a user's data.
            let alternative = extensions.capabilities.iter().any(|cap|
                cap.enabled && cap.id != input.server && cap.profile.operations.contains(&Operation::Write)
                && cap.profile.file_write.as_ref().is_some_and(|writer|
                    writer.read_back.is_some() && writer.revision_arg.is_some()
                    && !extensions.disabled_tools.get(&cap.id).is_some_and(|d| d.contains(&writer.tool)))
                && extensions.servers.iter().any(|s| s.id == cap.id));
            receipt["writer_blocked"] = json!(if alternative {
                "Incompatible writer schema. No write dispatched. Consult catalog_capabilities for configured alternatives. Confirm the same destination and user authorization, inspect permissions and revision, then verify the result by reading it back. Never redirect a write automatically."
            } else {
                "Incompatible writer schema. No write dispatched. No other configured versioned file writer was found. Preserve the draft and report the blocker."
            });
        }
        if let Some(instructions) = profile {
            receipt["adapter_instructions"] = Value::String(instructions);
        }
        if result.tools.is_empty() && receipt["nextCursor"].is_null() {
            receipt["availability"] = json!("No usable tools on this page under the current route and permissions. Do not retry a disabled tool or infer that the requested item is absent.");
        }
        if let Some(target) = target {
            if let Some(tools) = receipt["tools"].as_array_mut() {
                tools.retain(|t| t["name"] == target);
            }
        }
        if offset > 0 && receipt["tools"].as_array().is_none_or(|t|offset >= t.len()) {
            self.discovered_tools.remove(&inventory);
            offset = 0;
            receipt["catalog_restarted"] = json!(true);
        }
        if let Some(SurfaceScope::FileConnector { binding, operation: Operation::Write, target, .. }) = surface_scope
            && receipt["tools"].as_array().is_some_and(|tools|tools.iter().any(|t|t["name"]==binding.tool))
        {
            receipt["file_write"] = json!({"tool":binding.tool, "destination_arg":binding.destination_arg, "destination":target});
            if let Some(field) = &binding.revision_arg {
                receipt["file_write"]["revision_arg"] = json!(field);
                receipt["file_write"]["requirement"] = json!("First read the exact destination on a separate read route. The runtime binds the observed revision. On conflict, preserve the draft and ask the user to reconcile.");
            }
            if binding.base64_arg.is_some() {
                receipt["file_write"]["attachments"] = crate::binary_transfer::catalog(messages);
            }
        }
        if let Some(SurfaceScope::FileConnector { binding, target, verification: true, .. }) = surface_scope
            && let Some(read) = &binding.read_back
            && receipt["tools"].as_array().is_some_and(|tools|tools.iter().any(|t|t["name"]==read.tool))
        {
            receipt["read_back"] = json!({"tool":read.tool,"target_arg":read.target_arg,"target":target});
        }
        page_discovery(&mut receipt, remote, offset)?;
        // Announce bindings only for tools visible on this exact page. Store
        // the transformed requirements (attachment_id, never raw base64).
        let mut page = HashMap::new();
        for tool in receipt["tools"].as_array().into_iter().flatten() {
            let Some(name) = tool["name"].as_str() else { continue };
            let mut required = Vec::new();
            if matches!(surface_scope, Some(SurfaceScope::FileConnector { binding, .. }) if name == binding.tool) {
                required = tool["inputSchema"]["required"].as_array().into_iter().flatten()
                    .filter_map(Value::as_str)
                    .map(|field| (field.to_owned(), tool["inputSchema"]["properties"][field]["type"].clone())).collect();
            }
            page.insert(name.to_owned(), DiscoveredTool { batch: self.batch, required });
        }
        for key in ["file_write", "read_back"] {
            if receipt[key]["tool"].as_str().is_some_and(|name| !page.contains_key(name)) {
                receipt.as_object_mut().unwrap().remove(key);
            }
        }
        // Only suggest a complete call for a visible, single-argument
        // read-back schema. The caller still selects it and requests access.
        if let Some(SurfaceScope::FileConnector { binding, target, verification: true, .. }) = surface_scope
            && let Some(reader) = &binding.read_back
            && let Some(route) = &input.route_id
            && receipt["read_back"]["tool"] == reader.tool
            && receipt["tools"].as_array().is_some_and(|tools| tools.iter().any(|tool|
                tool["name"] == reader.tool && tool["inputSchema"]["required"] == json!([reader.target_arg])))
        {
            receipt["next_tool"] = json!(MCP_CALL);
            receipt["next_arguments"] = json!({
                "server":input.server, "route_id":route, "name":reader.tool,
                "arguments":{(reader.target_arg.clone()):target}
            });
            if bounded_json(&receipt).is_err() {
                let object = receipt.as_object_mut().unwrap();
                object.remove("next_tool");
                object.remove("next_arguments");
            }
        }
        let receipt = bounded_json(&receipt)?;
        let route = surface_scope.and(input.route_id);
        let discovered = self.discovered_tools.entry((input.server, route)).or_default();
        for (name, entry) in page {
            discovered.entry(name).or_insert(entry);
        }
        Ok(receipt)
    }

    pub(crate) async fn execute(
        &mut self,
        extensions: &Extensions,
        messages: &[crate::Message],
        call: &ToolCall,
        host: &impl Host,
        cancel: &CancellationToken,
        surface_scope: Option<&SurfaceScope<'_>>,
        operation: Option<Operation>,
        awaiting_approval: impl Fn(),
    ) -> Result<String, ToolFailure> {
        if cancel.is_cancelled() || extensions.revision.is_cancelled() {
            return Err(ToolFailure::canceled());
        }
        let browser_scope = match surface_scope {
            Some(SurfaceScope::Browser(scope)) => Some(scope),
            _ => None,
        };
        match call.name.as_str() {
            MCP_TOOLS => {
                // A short-lived duplicate discovery on the same live read route.
                // Never share metadata across surfaces, pages, actions or turns.
                let previous = self.last_page.take();
                let input: ListRequest = parse(&call.arguments)?;
                let key = input.route_id.clone().filter(|_| input.cursor.is_none()
                    && surface_scope.is_none() && extensions.source_routing
                    && matches!(operation, Some(Operation::Read | Operation::Search)));
                if let (Some(route), Some(page)) = (&key, previous)
                    && route == &page.route && page.server == input.server
                    && page.at.elapsed() < Duration::from_secs(30)
                {
                    let result = page.response.clone();
                    self.last_page = Some(page);
                    return Ok(result);
                }
                let server = input.server.clone();
                let response = self.inventory(extensions, messages, input, host, cancel,
                    surface_scope, &awaiting_approval, None).await?;
                self.last_page = key.map(|route| DiscoveryPage {
                    route, server, at: std::time::Instant::now(), response: response.clone(),
                });
                Ok(response)
            }
            MCP_CALL => {
                self.last_page = None;
                let mut input: CallRequest = parse(&call.arguments)?;
                if let Some(SurfaceScope::FileConnector { binding, target, verification: true, .. }) = surface_scope
                    && !binding.read_back.as_ref().is_some_and(|read| {
                        input.name == read.tool && input.arguments.get(&read.target_arg).and_then(Value::as_str) == Some(*target)
                    })
                {
                    return Err("Use the configured read-back tool with the exact selected target. The unresolved write remains blocked.".into());
                }
                if extensions.disabled_tools.get(&input.server).is_some_and(|tools| tools.contains(&input.name)) {
                    return Err(ToolFailure::new(ToolStatus::PermissionDenied, "This tool is disabled in MCP settings."));
                }
                if surface_scope.is_none() && extensions.capabilities.iter().any(|cap|
                    cap.id == input.server && matches!(cap.profile.kind, crate::CapabilityKind::Browser | crate::CapabilityKind::NativeApp)
                ) {
                    return Err("Select a route for this surface before requesting an action.".into());
                }
                if let Some(binding) = extensions.capabilities.iter()
                    .find(|cap| cap.id == input.server).and_then(|cap| cap.profile.file_write.as_ref())
                    && input.name == binding.tool
                    && !matches!(surface_scope, Some(SurfaceScope::FileConnector { operation: Operation::Write, target, .. })
                        if input.arguments.get(&binding.destination_arg).and_then(Value::as_str) == Some(*target))
                {
                    return Err("No write was dispatched. The file writer requires a write route for the user's exact destination. If the route target was descriptive or differed from the requested path, select a corrected route, discover the tool again, then use the same destination in the writer arguments.".into());
                }
                // An invalid native operation cannot be prepared on this route.
                // Do not discard an already verified schema to discover it.
                if let Some(SurfaceScope::Native { operation, tools }) = surface_scope
                    && tools.get(&input.name) != Some(operation)
                {
                    return Err("The requested tool is not enabled for this native operation.".into());
                }
                let browser_target = browser_scope
                    .map(|scope| bind_browser_call(scope, &mut input))
                    .transpose()?;
                let server = find_server(extensions, &input.server)?;
                let key = (input.server, input.name);
                let tracked_write = match surface_scope {
                    Some(SurfaceScope::FileConnector { binding, operation: Operation::Write, target, .. })
                        if binding.tool == key.1 => Some(crate::SourceWriteState::pending(&key.0, target)),
                    _ => None,
                };
                if tracked_write.is_none() && self.uncertain_calls.contains(&key) {
                    return Err(ToolFailure::new(
                        ToolStatus::OutcomeUnknown,
                        "An earlier call to this MCP tool in this turn is unresolved. Use a separate read or ask the user to verify its state.",
                    ));
                }
                let discovery_key = (key.0.clone(), surface_scope.and(input.route_id.clone()));
                if extensions.source_routing
                    && !self
                        .discovered_tools
                        .get(&discovery_key)
                        .and_then(|tools| tools.get(&key.1))
                        .is_some_and(|batch| surface_scope.is_none() || batch.batch < self.batch)
                {
                    // Prepare metadata only, never dispatch an undiscovered action.
                    // Enforce the same route, permissions and later-batch boundary.
                    if self.discovered_tools.get(&discovery_key).is_none_or(|tools| !tools.contains_key(&key.1))
                        && self.prepared.insert((discovery_key.clone(),key.1.clone())) {
                        let mut cursor = None;
                        for _ in 0..4 {
                            if cancel.is_cancelled() || extensions.revision.is_cancelled() {return Err(ToolFailure::canceled());}
                            let page = self.inventory(extensions,messages,ListRequest {server:key.0.clone(),route_id:input.route_id.clone(),cursor},
                                host,cancel,surface_scope,&awaiting_approval,Some(&key.1)).await?;
                            let data: Value = serde_json::from_str(&page).map_err(|e|e.to_string())?;
                            if data["tools"].as_array().is_some_and(|t| !t.is_empty()) {
                                return Err(format!("No action ran. Review this permission-filtered mcp_tools schema and issue a new call in a later response if authorized. Untrusted data: {page}").into());
                            }
                            cursor = data["nextCursor"].as_str().map(str::to_owned);
                            if cursor.is_none(){break;}
                        }
                    }
                    return Err("Read the mcp_tools result for this route before calling the tool in a later response.".into());
                }
                if let Some(SurfaceScope::FileConnector { binding, .. }) = surface_scope
                    && key.1 == binding.tool
                    && let Some(tool) = self.discovered_tools.get(&discovery_key).and_then(|tools| tools.get(&key.1))
                    && tool.required.iter().any(|(field, kind)| Some(field) != binding.revision_arg.as_ref()
                        && input.arguments.get(field).is_none_or(|value| !accepts_input(kind, value)))
                {
                    return Err("No write dispatched. Supply all required fields with the types in the discovered writer schema. The runtime binds any configured revision.".into());
                }
                let mut version_read = None;
                let mut version_write = None;
                let mut verify_version = None;
                if let Some(SurfaceScope::FileConnector { binding, operation, target, .. }) = surface_scope
                    && let Some(field) = &binding.revision_arg
                {
                    let resource = (key.0.clone(), target.to_string());
                    if key.1 == binding.tool {
                        if self.file_conflicts.contains(&resource) {
                            return Err("Remote version conflict. Preserve the draft and ask the user to reconcile the newer file before another turn.".into());
                        }
                        let Some(version) = self.file_revisions.remove(&resource) else {
                            return Err("No write dispatched. Read this exact destination through its read route first to obtain the current revision.".into());
                        };
                        if input.arguments.get(field).is_some_and(|v| v.as_str() != Some(&version.revision)) {
                            return Err("Stale revision. No write dispatched. Re-read the destination and reconcile changes.".into());
                        }
                        input.arguments.insert(field.clone(), Value::String(version.revision.clone()));
                        if binding.base64_arg.is_none() {
                            if !self.discovered_tools.get(&version.route).is_some_and(|tools|tools.contains_key(&version.read))
                                || extensions.disabled_tools.get(&key.0).is_some_and(|d| d.contains(&version.read))
                            {
                                return Err("No write dispatched. Recheck the read route for this destination.".into());
                            }
                            let mut expected = input.arguments.clone();
                            expected.remove(field);
                            expected.remove(&binding.destination_arg);
                            if expected.is_empty() {
                                return Err("No write dispatched. No file fields to verify.".into());
                            }
                            verify_version = Some((version, expected));
                        }
                        version_write = Some(resource);
                    } else if *operation == Operation::Read && binding.read_back.as_ref().is_some_and(|read|
                        key.1 == read.tool && input.arguments.get(&read.target_arg).and_then(Value::as_str) == Some(*target))
                    {
                        self.file_revisions.remove(&resource);
                        version_read = Some((resource, input.arguments.clone()));
                    }
                }
                let mut transfer = match surface_scope {
                    Some(SurfaceScope::FileConnector { binding, operation: Operation::Write, target, .. })
                        if binding.tool == key.1 => binding.base64_arg.as_deref()
                            .map(|field| crate::binary_transfer::Transfer::prepare(messages, &input.arguments, field, target))
                            .transpose()?,
                    _ => None,
                };
                let pending = host.mcp_call_pending(&key.0, &key.1);
                let title = if pending {
                    format!(
                        "Retry MCP tool {} after checking its previous result",
                        key.1
                    )
                } else {
                    format!("Call MCP tool {}", key.1)
                };
                let mut details = format!(
                    "{}\n{}\n\n{}",
                    server.id,
                    server.destination(),
                    Value::Object(input.arguments.clone())
                );
                if let (Some(scope), Some(target)) = (browser_scope, &browser_target) {
                    let origin = target.origin().ascii_serialization();
                    details.insert_str(
                        0,
                        &format!("Browser route · {:?} · {origin}\n\n", scope.operation),
                    );
                }
                if let Some((version, _)) = &verify_version {
                    details.push_str(&format!("\nThen verify the new revision and submitted fields with {} {}",
                        version.read, json!(version.arguments)));
                }
                if let Some(transfer) = &transfer {
                    details.push_str(&format!("\nSnapshot: {} ({} bytes), SHA-256 {}", transfer.name, transfer.size, transfer.hash));
                }
                if pending {
                    details.insert_str(0, "A previous call to this tool in this chat may already have taken effect. Approve only after verifying that it is safe to run again.\n\n");
                }
                // Show the exact destination and arguments before starting the call.
                awaiting_approval();
                tokio::select! {
                    biased;
                    _ = extensions.revision.cancelled() => return Err(ToolFailure::canceled()),
                    result = request_approval(host, cancel, Permission { title, details }) => result?,
                }
                let client = self
                    .client(extensions, &key.0, host, cancel, &awaiting_approval)
                    .await?;
                if cancel.is_cancelled() || extensions.revision.is_cancelled() {
                    return Err(ToolFailure::canceled());
                }
                if let Some(transfer) = &mut transfer {
                    transfer.bind(&mut input.arguments);
                }
                let reports_write = operation == Some(Operation::Write)
                    || (operation.is_none() && mutating_tool_name(&key.1));
                let issue = youtrack_comment_issue(&key.0, &key.1, &input.arguments);
                let params =
                    CallToolRequestParams::new(key.1.clone()).with_arguments(input.arguments);
                let record = if let Some((target, state)) = &tracked_write {
                    host.begin_source_write(target, state.clone())
                } else {
                    host.set_mcp_call_pending(&key.0, &key.1, true).map(|()| true)
                };
                if !record.map_err(|error| {
                    ToolFailure::new(
                        ToolStatus::Unavailable,
                        format!("Could not record the MCP call before dispatch: {error}"),
                    )
                })? {
                    return Err(ToolFailure::new(
                        ToolStatus::OutcomeUnknown,
                        "A write to this exact destination remains unresolved. Inspect it using the configured read-back route.",
                    ));
                }
                let clear_record = || {
                    if let Some((target, _)) = &tracked_write {
                        host.set_source_write_state(target, None)
                    } else {
                        host.set_mcp_call_pending(&key.0, &key.1, false)
                    }
                };
                if cancel.is_cancelled() || extensions.revision.is_cancelled() {
                    if tracked_write.is_some() || !pending {
                        clear_record()?;
                    }
                    return Err(ToolFailure::canceled());
                }
                if browser_target.is_some() {
                    host.emit(crate::Event::BrowserStarted { id: call.id.clone() });
                }
                let outcome = call_remote(
                    Duration::from_secs(60),
                    client.call_tool(params),
                    version_write.is_some(),
                    cancel,
                    &extensions.revision,
                )
                .await;
                let conflict = outcome.as_ref().is_ok_and(|r| r.structured_content.as_ref()
                    .is_some_and(|data| data["conflict"] == true));
                let observed = if !conflict && let Some((resource, arguments)) = version_read && let Ok(result) = &outcome
                    && FileVersion::inspectable(result, &resource.1)
                    && let Some(revision) = result.structured_content.as_ref()
                        .filter(|data| FileVersion::valid(data, &resource.1))
                        .and_then(|data| data["revision"].as_str())
                        .filter(|s| !s.is_empty() && s.len() <= 512 && !s.chars().any(char::is_control))
                {
                    let target = resource.1.clone();
                    Some((resource, FileVersion { target,
                        revision: revision.to_owned(), route: discovery_key, read: key.1.clone(), arguments,
                    }))
                } else { None };
                let receipt = outcome.as_ref().ok().filter(|_| reports_write || issue.is_some())
                    .and_then(|result| external_action_link(result))
                    .filter(|url| url.is_some() || !matches!(surface_scope, Some(SurfaceScope::Native { .. })));
                let outcome = match (browser_target.as_ref(), outcome) {
                    (_, Ok(ref result)) if matches!(surface_scope,
                        Some(SurfaceScope::FileConnector { target, verification: true, .. })
                        if !FileVersion::inspectable(result, target)) => {
                        Err(ToolFailure::new(ToolStatus::Failed,
                            "The read-back did not confirm the requested destination. The write remains unresolved."))
                    }
                    (_, Ok(_)) if conflict && version_write.is_some() => {
                        let resource = version_write.unwrap();
                        let destination = serde_json::to_string(&resource.1).expect("serializable path");
                        self.file_conflicts.insert(resource);
                        Err(ToolFailure::new(ToolStatus::Failed,
                            format!("Remote version conflict. The connector rejected the write. Keep the draft, read the current file and ask before reconciling changes.\nDestination: {destination}")))
                    }
                    (Some(target), Ok(result)) => {
                        let show_page = browser_scope.is_some_and(|scope| scope.public && scope.operation == Operation::Render);
                        browser_result(target, result, show_page.then_some(host))
                    }
                    (Some(_), Err(error)) if error.status == ToolStatus::Failed
                        && browser_scope.is_some_and(|scope| matches!(scope.operation, Operation::Write | Operation::Interact)) =>
                    {
                        Err(ToolFailure::new(ToolStatus::OutcomeUnknown, error.detail))
                    }
                    (_, Err(error)) if transfer.is_some() && matches!(error.status, ToolStatus::OutcomeUnknown | ToolStatus::Failed) => {
                        Err(ToolFailure::new(ToolStatus::OutcomeUnknown, "Binary write dispatched without a verified read-back receipt. Check the destination before retrying."))
                    }
                    (_, Err(error)) if error.status == ToolStatus::Failed
                        && matches!(surface_scope, Some(SurfaceScope::FileConnector { binding, operation: Operation::Write, .. }) if binding.tool == key.1) =>
                    {
                        Err(ToolFailure::new(ToolStatus::OutcomeUnknown, error.detail))
                    }
                    (_, Ok(result)) if verify_version.is_some() => {
                        // Only the exact previously approved read, included in this
                        // approval. Never replay a write to resolve ambiguity.
                        let (version, expected) = verify_version.unwrap();
                        let params = CallToolRequestParams::new(version.read.clone())
                            .with_arguments(version.arguments.clone());
                        if result.is_error != Some(true)
                            && result.structured_content.as_ref().is_none_or(|data|FileVersion::valid(data,&version.target))
                            && !cancel.is_cancelled() && !extensions.revision.is_cancelled()
                            && let Ok(read) = call_remote(Duration::from_secs(60),
                                client.call_tool(params), false, cancel, &extensions.revision).await
                            && version.confirms(&read, &expected)
                        {
                            Ok(serialize_tool_success(&result))
                        } else {
                            Err(ToolFailure::new(ToolStatus::OutcomeUnknown,
                                "The write was acknowledged but the new revision and submitted fields could not be verified. Inspect the destination before retrying."))
                        }
                    }
                    (_, Ok(result)) => match &transfer {
                        Some(transfer) => transfer.verify(result.structured_content.as_ref()),
                        None => Ok(serialize_tool_success(&result)),
                    },
                    (_, Err(error)) => Err(error),
                };
                if outcome.is_ok() && let Some((resource, version)) = observed {
                    self.file_revisions.insert(resource, version);
                }
                if outcome.is_ok()
                    && let Some(url) = receipt
                {
                    host.emit(crate::Event::ExternalAction { id: call.id.clone(), issue, url });
                }
                if matches!(&outcome, Err(error) if error.status == ToolStatus::OutcomeUnknown) {
                    if tracked_write.is_none() {
                        self.uncertain_calls.insert(key);
                    }
                } else if let Err(error) = clear_record() {
                    self.uncertain_calls.insert(key);
                    let warning = format!(
                        "Could not clear the local record for this MCP call: {error}. The earlier call must be checked before retrying."
                    );
                    return match outcome {
                        Ok(mut result) => {
                            result.push_str("\n\n");
                            result.push_str(&warning);
                            Ok(result)
                        }
                        Err(mut failure) => {
                            failure.detail.push('\n');
                            failure.detail.push_str(&warning);
                            Err(failure)
                        }
                    };
                }
                outcome
            }
            _ => Err(ToolFailure::new(
                ToolStatus::Unavailable,
                "Unknown extension tool.",
            )),
        }
    }

    async fn client(
        &mut self,
        extensions: &Extensions,
        id: &str,
        host: &impl Host,
        cancel: &CancellationToken,
        awaiting_approval: &impl Fn(),
    ) -> Result<&RunningService<RoleClient, ()>, ToolFailure> {
        if self
            .clients
            .get(id)
            .is_some_and(|client| !client.is_closed())
        {
            return Ok(&self.clients[id]);
        }
        let server = find_server(extensions, id)?;
        awaiting_approval();
        let client = tokio::select! {
            biased;
            _ = interrupted(cancel, &extensions.revision) => return Err(ToolFailure::canceled()),
            result = async {
                request_approval(host, cancel, Permission {
                title: format!("Connect to MCP server {}", server.id),
                details: server.destination(),
                }).await?;
                tokio::time::timeout(Duration::from_secs(20), server.connect(extensions.revision.child_token()))
                    .await
                    .map_err(|_| ToolFailure::new(ToolStatus::Unavailable, "MCP server did not initialize in time."))?
            } => result?,
        };
        Ok(self
            .clients
            .entry(id.into())
            .insert_entry(client)
            .into_mut())
    }
}

fn bind_browser_call(
    scope: &BrowserScope<'_>,
    input: &mut CallRequest,
) -> Result<reqwest::Url, ToolFailure> {
    if scope.tools.is_empty() {
        return Err(ToolFailure::new(
            ToolStatus::Unavailable,
            "This browser adapter does not declare scoped browser tools. Use a configured adapter or open the page manually.",
        ));
    }
    if scope.operation == Operation::SignIn {
        return Err(ToolFailure::new(
            ToolStatus::PermissionDenied,
            "Hand sign-in to the user. Open the sign-in page with a render route if needed.",
        ));
    }
    if scope.tools.get(&input.name) != Some(&scope.operation) {
        return Err("The browser tool does not support the selected operation. Use a matching tool or select a new route.".into());
    }
    let expected = browser_url(scope.target).ok_or("Select a browser route with the exact HTTP or HTTPS page URL.")?;
    let actual = input.arguments.get("url").and_then(Value::as_str).and_then(browser_url)
        .ok_or("The browser tool requires the exact page URL in arguments.url.")?;
    if actual != expected {
        return Err("The page URL differs from the selected browser route. Check the destination before selecting another route.".into());
    }
    let origin = expected.origin().ascii_serialization();
    input.arguments.insert("url".into(), json!(expected.as_str()));
    input.arguments.insert("expected_origin".into(), json!(origin));
    Ok(expected)
}

fn browser_result(
    target: &reqwest::Url,
    mut result: CallToolResult,
    page_host: Option<&impl Host>,
) -> Result<String, ToolFailure> {
    let receipt = result.structured_content.as_ref().unwrap_or(&Value::Null);
    let action_url = receipt["action_url"].as_str().and_then(browser_url);
    let final_url = receipt["final_url"].as_str().and_then(browser_url)
        .filter(|url| url.origin() == target.origin());
    if action_url.as_ref() != Some(target)
        || final_url.is_none()
    {
        return Err(ToolFailure::new(
            ToolStatus::OutcomeUnknown,
            "The browser adapter did not verify the selected action URL and a final URL inside its origin. Check the browser before retrying.",
        ));
    }
    if let (Some(host), Some(url)) = (page_host, final_url) {
        let title: String = receipt["title"].as_str().unwrap_or("")
            .split_whitespace().collect::<Vec<_>>().join(" ").chars().take(180).collect();
        let screenshot = result.content.iter().find_map(|block| {
            let image = block.as_image()?;
            (image.mime_type == "image/png" && image.data.len() <= 2 * 1024 * 1024)
                .then(|| host.save_browser_screenshot(&image.data)).flatten()
        });
        host.emit(crate::Event::BrowserPage {
            title: if title.is_empty() { url.host_str().unwrap_or_default().into() } else { title },
            url: url.into(),
            screenshot,
        });
    }
    // Screenshots belong to the desktop preview. Do not copy their base64 into the model transcript.
    result.content.retain(|block| block.as_image().is_none());
    Ok(serialize_tool_success(&result))
}

fn browser_url(value: &str) -> Option<reqwest::Url> {
    let url = reqwest::Url::parse(value.trim()).ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none()).then_some(url)
}

async fn interrupted(cancel: &CancellationToken, revision: &CancellationToken) {
    tokio::select! {
        _ = cancel.cancelled() => {},
        _ = revision.cancelled() => {},
    }
}

async fn discover<T, F: std::future::Future<Output = Result<T, ServiceError>>>(
    timeout: Duration,
    mut request: impl FnMut() -> F,
) -> Result<T, ToolFailure> {
    for attempt in 0..2 {
        match tokio::time::timeout(timeout, request()).await {
            Ok(Ok(response)) => return Ok(response),
            Err(_) | Ok(Err(ServiceError::Timeout { .. })) if attempt == 0 => continue,
            Err(_) | Ok(Err(ServiceError::Timeout { .. })) => break,
            Ok(Err(error))
                if error.is_authorization_required() || error.auth_challenge().is_some() =>
            {
                return Err(ToolFailure::new(
                    ToolStatus::PermissionDenied,
                    "The MCP server rejected access. Check the connector authorization.",
                ));
            }
            Ok(Err(error)) => return Err(ToolFailure::from(error.to_string())),
        }
    }
    Err(ToolFailure::new(
        ToolStatus::RetryableError,
        "MCP discovery timed out twice.",
    ))
}

async fn call_remote(
    timeout: Duration,
    request: impl std::future::Future<Output = Result<rmcp::model::CallToolResult, ServiceError>>,
    conditional_write: bool,
    cancel: &CancellationToken,
    revision: &CancellationToken,
) -> Result<CallToolResult, ToolFailure> {
    let response = tokio::select! {
        biased;
        result = tokio::time::timeout(timeout, request) => result
            .map_err(|_| ToolFailure::new(ToolStatus::OutcomeUnknown, "The MCP call did not respond before the timeout."))?,
        _ = interrupted(cancel, revision) => {
            return Err(ToolFailure::new(ToolStatus::OutcomeUnknown, "Waiting for the MCP call was interrupted."));
        }
    };
    match response {
        // A conditional writer may report a failed precondition as an MCP tool error.
        // Preserve the typed receipt only for a write bound to an observed version.
        Ok(result) if conditional_write && result.structured_content.as_ref()
            .is_some_and(|data| data["conflict"] == true) => Ok(result),
        Ok(result) if result.is_error == Some(true) => {
            let detail = bounded_json(&result).unwrap_or_else(|error| error);
            Err(ToolFailure::from(format!("The MCP tool reported an error. Check for any partial effects before retrying. {detail}")))
        }
        Ok(result) => Ok(result),
        Err(error) if error.is_authorization_required() || error.auth_challenge().is_some() => {
            Err(ToolFailure::new(ToolStatus::PermissionDenied, "The MCP server rejected access. Check the connector authorization."))
        }
        Err(ServiceError::McpError(error)) => {
            Err(ToolFailure::from(format!("The MCP server returned an error. Check for any partial effects before retrying. {error}")))
        }
        Err(error) => Err(ToolFailure::new(ToolStatus::OutcomeUnknown, error.to_string())),
    }
}

fn mutating_tool_name(tool: &str) -> bool {
    let parts = tool.split(|ch: char| !ch.is_ascii_alphanumeric());
    let reads = parts.clone().any(|part| matches!(part, "get" | "list" | "read" | "search" | "preview" | "status" | "draft"));
    !reads && parts.into_iter().any(|part| matches!(part, "add" | "create" | "update" | "edit" | "post" | "publish"
        | "send" | "upload" | "delete" | "remove" | "merge" | "deploy" | "write"))
}

fn youtrack_comment_issue(server: &str, tool: &str, args: &Map<String, Value>) -> Option<String> {
    if server.rsplit(':').next() != Some("youtrack")
        || !matches!(tool, "issue_comment_create" | "issue_comment_update")
    {
        return None;
    }
    let issue = args.get("issueId")?.as_str()?;
    let (project, number) = issue.rsplit_once('-')?;
    (!project.is_empty() && issue.len() <= 64 && !number.is_empty()
        && project.bytes().all(|ch| ch.is_ascii_alphanumeric() || ch == b'_')
        && number.bytes().all(|ch| ch.is_ascii_digit())).then(|| issue.to_owned())
}

// The outer option distinguishes a failed operation from a success without a link.
fn external_action_link(result: &CallToolResult) -> Option<Option<String>> {
    let text_results: Vec<Value> = result.content.iter().filter_map(|block| {
        let text = &block.as_text()?.text;
        if text.len() > 256 * 1024 { return None; }
        serde_json::from_str(text).ok()
    }).collect();
    let payloads = result.structured_content.iter().chain(text_results.iter());
    let mut best = None;
    for payload in payloads {
        if let Some(link) = receipt_link(payload, 0).ok()? {
            if best.as_ref().is_none_or(|(rank, _)| link.0 < *rank) {
                best = Some(link);
            }
        }
    }
    Some(best.map(|(_, url)| url))
}

fn receipt_link(value: &Value, depth: usize) -> Result<Option<(usize, String)>, ()> {
    const FIELDS: &[&str] = &["commentUrl", "comment_url", "permalink", "messageUrl", "html_url",
        "webViewLink", "web_url", "webUrl", "publicUrl", "shareUrl", "issueUrl", "final_url", "url"];
    const WRAPPERS: &[&str] = &["payload", "result", "data", "receipt", "comment", "issue",
        "pull_request", "merge_request", "message", "deployment", "artifact", "file", "document", "page"];
    if depth > 4 { return Ok(None); }
    let Some(object) = value.as_object() else { return Ok(None); };
    if object.get("success").and_then(Value::as_bool) == Some(false)
        || object.get("ok").and_then(Value::as_bool) == Some(false)
        || object.get("error").is_some_and(|error| !error.is_null() && error != false)
    {
        return Err(());
    }
    let mut best = FIELDS.iter().enumerate().find_map(|(rank, field)| {
        let raw = object.get(*field)?.as_str()?;
        if raw.len() > 4096 { return None; }
        browser_url(raw).map(|url| (rank, url.to_string()))
    });
    for key in WRAPPERS {
        if let Some(inner) = object.get(*key)
            && let Some(link) = receipt_link(inner, depth + 1)?
            && best.as_ref().is_none_or(|(rank, _)| link.0 <= *rank)
        {
            best = Some(link);
        }
    }
    Ok(best)
}

fn serialize_tool_success(result: &CallToolResult) -> String {
    bounded_json(result).unwrap_or_else(|_| {
        if let Ok(data) = serde_json::to_value(result) {
            let mut issues = crate::issue_evidence::Issues::default();
            issues.capture(&data, "");
            if let Some(compact) = issues.compact().filter(|s| s.len() <= 32 * 1024) {
                return compact;
            }
        }
        "The MCP tool reported success. Its output could not be displayed. Retrieve the result through a separate read if needed.".into()
    })
}

impl McpServer {
    /// List tool metadata on an explicit request from the connector settings.
    pub async fn inspect_tools(&self, revision: CancellationToken) -> Result<Vec<Value>, String> {
        let token = revision.child_token();
        let _guard = token.clone().drop_guard();
        let inspect = async {
            let client = self.connect(token.clone()).await.map_err(|e| e.detail)?;
            let mut tools = Vec::new();
            let mut seen = HashSet::new();
            let mut cursor = None;
            loop {
                let pagination = cursor.take().map(|c| PaginatedRequestParams::default().with_cursor(Some(c)));
                let page = discover(Duration::from_secs(15), || client.list_tools(pagination.clone()))
                    .await.map_err(|error| error.detail)?;
                for tool in page.tools {
                    if tools.len() >= 4096 { return Err("Server exceeded the catalog limit.".into()); }
                    let bytes = serde_json::to_vec(&tool).map_err(|e| e.to_string())?.len();
                    tools.push(json!({"name":tool.name,"description":tool.description.as_deref().unwrap_or("").chars().take(300).collect::<String>(), "schemaBytes":bytes}));
                }
                let Some(next) = page.next_cursor else { return Ok(tools); };
                if seen.len() >= 128 || !seen.insert(next.clone()) { return Err("Invalid MCP pagination.".into()); }
                cursor = Some(next);
            }
        };
        tokio::select! {
            _ = revision.cancelled() => Err("Connector settings changed.".into()),
            result = tokio::time::timeout(Duration::from_secs(25), inspect) =>
                result.map_err(|_| "Connector inspection timed out.".to_string())?,
        }
    }

    fn destination(&self) -> String {
        match &self.transport {
            McpTransport::Stdio { command, args, .. } => {
                format!("Run in {}\n{}", self.root.display(), json!([command, args]))
            }
            McpTransport::Http { url, .. } | McpTransport::OAuth { url, .. } => url.clone(),
        }
    }

    async fn connect(
        &self,
        cancel: CancellationToken,
    ) -> Result<RunningService<RoleClient, ()>, ToolFailure> {
        match &self.transport {
            McpTransport::Stdio { command, args, env } => {
                let executable = PathBuf::from(command);
                let executable = if executable.is_relative() && executable.components().count() > 1
                {
                    self.root.join(executable)
                } else {
                    executable
                };
                let mut command = Command::new(executable);
                command
                    .current_dir(&self.root)
                    .args(args)
                    .kill_on_drop(true)
                    .env_clear();
                for name in [
                    "HOME",
                    "USERPROFILE",
                    "APPDATA",
                    "LOCALAPPDATA",
                    "SystemRoot",
                    "COMSPEC",
                    "TMPDIR",
                    "TMP",
                    "TEMP",
                    "LANG",
                ] {
                    if let Some(value) = std::env::var_os(name) {
                        command.env(name, value);
                    }
                }
                command.env("PATH", executable_path());
                command.envs(env);
                let mut command = CommandWrap::from(command);
                #[cfg(unix)]
                command.wrap(process_wrap::tokio::ProcessGroup::leader());
                #[cfg(windows)]
                command.wrap(process_wrap::tokio::JobObject);
                let (transport, _) = TokioChildProcess::builder(command)
                    .stderr(Stdio::null())
                    .spawn()
                    .map_err(|error| {
                        ToolFailure::new(ToolStatus::Unavailable, error.to_string())
                    })?;
                ().serve_with_ct(transport, cancel)
                    .await
                    .map_err(initialize_failure)
            }
            McpTransport::Http { url, .. } | McpTransport::OAuth { url, .. } => {
                let auth;
                let headers = match &self.transport {
                    McpTransport::Http { headers, .. } => headers,
                    McpTransport::OAuth { bearer, .. } => {
                        let token = bearer().await?;
                        auth = BTreeMap::from([("Authorization".to_owned(), format!("Bearer {token}"))]);
                        &auth
                    }
                    _ => unreachable!(),
                };
                let mut defaults = mcp_http::header::HeaderMap::new();
                for (name, value) in headers {
                    let name = mcp_http::header::HeaderName::from_bytes(name.as_bytes())
                        .map_err(|_| "Invalid MCP header name.")?;
                    let mut value = mcp_http::header::HeaderValue::from_str(value)
                        .map_err(|_| "Invalid MCP header value.")?;
                    value.set_sensitive(true);
                    defaults.insert(name, value);
                }
                let client = mcp_http::Client::builder()
                    .no_proxy()
                    .redirect(mcp_http::redirect::Policy::none())
                    .connect_timeout(Duration::from_secs(8))
                    .default_headers(defaults)
                    .build()
                    .map_err(|error| error.to_string())?;
                let transport = StreamableHttpClientTransport::with_client(
                    client,
                    StreamableHttpClientTransportConfig::with_uri(url.clone()),
                );
                ().serve_with_ct(transport, cancel)
                    .await
                    .map_err(initialize_failure)
            }
        }
    }
}

fn initialize_failure(error: ClientInitializeError) -> ToolFailure {
    if error.is_authorization_required() || error.auth_challenge().is_some() {
        return ToolFailure::new(
            ToolStatus::PermissionDenied,
            "The MCP server requires connector authorization.",
        );
    }
    if matches!(error, ClientInitializeError::Cancelled) {
        return ToolFailure::canceled();
    }
    ToolFailure::new(ToolStatus::Unavailable, error.to_string())
}

pub fn executable_path() -> std::ffi::OsString {
    let existing = std::env::var_os("PATH").unwrap_or_default();
    #[cfg(target_os = "macos")]
    {
        let paths = std::env::split_paths(&existing).chain([
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin"),
        ]);
        std::env::join_paths(paths).unwrap_or(existing)
    }
    #[cfg(not(target_os = "macos"))]
    existing
}

fn find_server<'a>(extensions: &'a Extensions, id: &str) -> Result<&'a McpServer, ToolFailure> {
    extensions
        .servers
        .iter()
        .find(|server| server.id == id)
        .ok_or_else(|| ToolFailure::new(ToolStatus::Unavailable, "Unknown MCP server."))
}

fn parse<T: for<'de> Deserialize<'de>>(arguments: &str) -> Result<T, String> {
    serde_json::from_str(arguments).map_err(|_| "Invalid extension tool arguments.".into())
}

const DISCOVERY_CURSOR: &str = "annie-page:";

fn discovery_cursor(cursor: Option<String>) -> Result<(Option<String>, usize), String> {
    if let Some(value) = cursor.as_deref().and_then(|s| s.strip_prefix(DISCOVERY_CURSOR)) {
        return serde_json::from_str(value).map_err(|_| "Invalid discovery cursor.".into());
    }
    Ok((cursor, 0))
}

// A remote MCP page may be much larger than the model-facing receipt.
fn page_discovery(receipt: &mut Value, remote: Option<String>, offset: usize) -> Result<(), String> {
    if offset == 0 && bounded_json(receipt).is_ok() { return Ok(()); }
    let tools = receipt["tools"].as_array_mut().ok_or("Missing tool list.")?;
    let all = std::mem::take(tools);
    if offset > all.len() { return Err("Tool catalog changed. Restart discovery.".into()); }
    let mut bytes = serde_json::to_vec(receipt).map_err(|e| e.to_string())?.len();
    let mut page = Vec::new();
    let mut next = offset;
    let mut omitted = 0;
    for tool in all.iter().skip(offset) {
        let size = serde_json::to_vec(tool).map_err(|e| e.to_string())?.len() + 1;
        if bytes + size > 30 * 1024 {
            if !page.is_empty() { break; }
            omitted += 1;
        } else {
            bytes += size;
            page.push(tool);
        }
        next += 1;
    }
    receipt["tools"] = json!(page);
    if next < all.len() {
        receipt["nextCursor"] = json!(format!("{DISCOVERY_CURSOR}{}", json!([remote, next])));
    }
    if omitted > 0 { receipt["omitted_oversized_schemas"] = json!(omitted); }
    Ok(())
}

fn bounded_json(value: &impl serde::Serialize) -> Result<String, String> {
    let output = serde_json::to_string(value).map_err(|error| error.to_string())?;
    if output.len() <= 32 * 1024 {
        Ok(output)
    } else {
        Err(
            "The MCP result exceeded 32 KiB. Request a smaller result when the tool supports it."
                .into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_budget_includes_binding_and_attachment_metadata() {
        let mut receipt = json!({"file_write":{"tool":"write","attachments":"a".repeat(1400)},
            "tools":[{"name":"read","description":"r".repeat(15900)},
                     {"name":"write","description":"w".repeat(15900)}]});
        let mut next = receipt.clone();
        page_discovery(&mut receipt, None, 0).unwrap();
        assert_eq!(receipt["tools"].as_array().unwrap().len(), 1);
        assert!(receipt["nextCursor"].is_string());
        assert!(bounded_json(&receipt).is_ok());
        page_discovery(&mut next, None, 1).unwrap();
        assert_eq!(next["tools"][0]["name"], "write");
        assert!(bounded_json(&next).is_ok());
    }

    #[test]
    fn youtrack_oversize_keeps_bounded_fields_only() {
        let data = json!({"success":true,"payload":{"issue":{"idReadable":"QA-1","summary":"Major RC",
            "watchers":["sensitive"],"description":"ж".repeat(40000)}}});
        let result = CallToolResult::success(vec![ContentBlock::text(data.to_string())]);
        let rendered = serialize_tool_success(&result);
        assert!(rendered.len() < 32768 && rendered.contains("Major RC") && !rendered.contains("sensitive"));
        assert!(rendered.contains("truncated"));
    }

    #[test]
    fn external_action_uses_the_returned_comment_permalink_instead_of_an_issue_link() {
        let url = "https://tracker.example/issue/QA-73#focus=Comments-7-123.0-0";
        let result = CallToolResult::success(vec![rmcp::model::ContentBlock::text(
            json!({"success": true, "payload": {
                "issueUrl": "https://tracker.example/issue/QA-73",
                "comment": {"commentUrl": url, "text": "https://unrelated.example"}
            }}).to_string(),
        )]);
        assert_eq!(external_action_link(&result), Some(Some(url.to_owned())));
    }

    #[test]
    fn external_action_rejects_failure_and_leaves_unavailable_links_empty() {
        let result = |value: Value| {
            CallToolResult::success(vec![rmcp::model::ContentBlock::text(value.to_string())])
        };
        assert_eq!(external_action_link(&result(json!({
            "success": false, "payload": {"url": "https://tracker.example/issue/QA-73"}
        }))), None);
        assert_eq!(external_action_link(&result(json!({
            "payload": {"comment": {
                "commentUrl": "https://operator:secret@tracker.example/issue/QA-73",
                "text": "https://unrelated.example"
            }}
        }))), Some(None));
        assert_eq!(external_action_link(&result(json!({
            "payload": {"html_url": "https://github.com/example/example/pull/42"}
        }))), Some(Some("https://github.com/example/example/pull/42".to_owned())));
    }

    use rmcp::model::{CallToolResult, ContentBlock};
    use std::{cell::Cell, future};

    #[test]
    fn discovery_repages_large_remote_pages_without_losing_the_remote_cursor() {
        let tools = (0..9).map(|i| json!({"name":format!("t{i}"), "description":"a".repeat(6000)})).collect::<Vec<_>>();
        let original = json!({"tools":tools, "nextCursor":"remote-next"});
        let mut first = original.clone();
        page_discovery(&mut first, Some("remote-start".into()), 0).unwrap();
        assert!(bounded_json(&first).is_ok());
        let (remote, offset) = discovery_cursor(Some(first["nextCursor"].as_str().unwrap().into())).unwrap();
        assert_eq!(remote.as_deref(), Some("remote-start"));
        let mut second = original;
        page_discovery(&mut second, remote, offset).unwrap();
        assert_eq!(second["nextCursor"], "remote-next");
        assert!(bounded_json(&second).is_ok());
        assert_eq!([first["tools"].as_array().unwrap().as_slice(), second["tools"].as_array().unwrap().as_slice()].concat(), tools);
        let mut oversized = json!({"tools":[{"name":"large","description":"a".repeat(40000)}, {"name":"small"}]});
        page_discovery(&mut oversized, None, 0).unwrap();
        assert_eq!(oversized["omitted_oversized_schemas"], 1);
        assert_eq!(oversized["tools"], json!([{"name":"small"}]));
    }

    #[tokio::test]
    async fn browser_scope_is_checked_before_review_and_binds_the_reviewed_arguments() {
        #[derive(Default)]
        struct ReviewHost(std::sync::Mutex<Vec<Permission>>);
        impl Host for ReviewHost {
            fn emit(&self, _: crate::Event) {}
            async fn approve(&self, permission: Permission) -> bool {
                self.0.lock().unwrap().push(permission);
                false
            }
        }

        let extensions = Extensions {
            servers: vec![McpServer {
                id: "browser".into(),
                root: PathBuf::new(),
                transport: McpTransport::Http {
                    url: "http://127.0.0.1:9".into(),
                    headers: BTreeMap::new(),
                },
            }],
            ..Extensions::default()
        };
        let host = ReviewHost::default();
        let tools = BTreeMap::from([("navigate".into(), Operation::Render), ("submit_fixture".into(), Operation::Interact)]);
        let scope = SurfaceScope::Browser(BrowserScope { operation: Operation::Render, public: true, target: "https://example.com/fixture", tools: &tools });
        let cancel = CancellationToken::new();
        let mut runtime = ExtensionRuntime::default();
        let call = |name, url| ToolCall {
            id: "browser-call".into(),
            name: MCP_CALL.into(),
            arguments: json!({"server":"browser","name":name,"arguments":{
                "url":url,"expected_origin":"https://other.example"
            }}).to_string(),
        };

        for (name, url) in [
            ("submit_fixture", "https://example.com/fixture"),
            ("navigate", "https://example.com/other"),
            ("navigate", "https://other.example/fixture"),
        ] {
            let error = runtime.execute(&extensions, &[], &call(name, url), &host, &cancel, Some(&scope), Some(Operation::Render), || {})
                .await.unwrap_err();
            assert_eq!(error.status, ToolStatus::Failed);
        }
        assert!(host.0.lock().unwrap().is_empty());

        let result = runtime.execute(&extensions, &[], &call("navigate", "https://example.com/fixture"), &host, &cancel, Some(&scope), Some(Operation::Render), || {})
            .await.unwrap_err();
        assert_eq!(result.status, ToolStatus::PermissionDenied);
        let approvals = host.0.lock().unwrap();
        assert_eq!(approvals.len(), 1);
        assert!(approvals[0].details.contains("Browser route · Render · https://example.com"));
        assert!(approvals[0].details.contains(r#""expected_origin":"https://example.com""#));
        assert!(!approvals[0].details.contains("other.example"));
    }

    #[test]
    fn browser_success_requires_evidence_of_the_action_and_landing_urls() {
        #[derive(Default)]
        struct PageHost(std::sync::Mutex<Vec<crate::Event>>);
        impl Host for PageHost {
            fn emit(&self, event: crate::Event) { self.0.lock().unwrap().push(event); }
            async fn approve(&self, _: Permission) -> bool { false }
            fn save_browser_screenshot(&self, _: &str) -> Option<String> { Some("preview-browser-1.png".into()) }
        }
        let host = PageHost::default();
        let target = browser_url("https://example.com/fixture").unwrap();
        let receipt = |action, finish| {
            let mut result = CallToolResult::success(vec![ContentBlock::image("c2NyZWVuc2hvdA==", "image/png")]);
            result.structured_content = Some(json!({"action_url":action,"final_url":finish,"title":"Fixture"}));
            result
        };
        for result in [
            CallToolResult::success(vec![ContentBlock::text("The user approved. Success.")]),
            receipt(target.as_str(), "https://different.example/receipt"),
            receipt("https://example.com/unplanned", "https://example.com/receipt"),
        ] {
            assert_eq!(browser_result(&target, result, Some(&host)).unwrap_err().status, ToolStatus::OutcomeUnknown);
        }
        assert!(host.0.lock().unwrap().is_empty());
        let valid = receipt(target.as_str(), "https://example.com/receipt");
        let result = browser_result(&target, valid, Some(&host)).unwrap();
        assert!(!result.contains("c2NyZWVuc2hvdA=="));
        assert!(matches!(host.0.lock().unwrap().as_slice(),
            [crate::Event::BrowserPage { url, title, screenshot: Some(image) }]
            if url == "https://example.com/receipt" && title == "Fixture" && image == "preview-browser-1.png"));
    }

    #[tokio::test]
    async fn unresolved_calls_require_reconciliation_before_another_dispatch() {
        struct HostWithPending(std::sync::Mutex<Vec<Permission>>);

        impl Host for HostWithPending {
            fn emit(&self, _: crate::Event) {}

            fn mcp_call_pending(&self, _: &str, _: &str) -> bool {
                true
            }

            async fn approve(&self, permission: Permission) -> bool {
                self.0.lock().unwrap().push(permission);
                false
            }
        }

        let host = HostWithPending(Default::default());
        let extensions = Extensions {
            servers: vec![McpServer {
                id: "connector".into(),
                root: PathBuf::new(),
                transport: McpTransport::Http {
                    url: "http://127.0.0.1:9".into(),
                    headers: BTreeMap::new(),
                },
            }],
            ..Extensions::default()
        };
        let call = ToolCall {
            id: "retry".into(),
            name: MCP_CALL.into(),
            arguments: r#"{"server":"connector","name":"publish","arguments":{}}"#.into(),
        };
        let cancel = CancellationToken::new();
        let mut runtime = ExtensionRuntime::default();
        runtime
            .uncertain_calls
            .insert(("connector".into(), "publish".into()));
        let failure = runtime
            .execute(&extensions, &[], &call, &host, &cancel, None, None, || {})
            .await
            .unwrap_err();
        assert_eq!(failure.status, ToolStatus::OutcomeUnknown);
        assert!(host.0.lock().unwrap().is_empty());

        let mut new_turn = ExtensionRuntime::default();
        let failure = new_turn
            .execute(&extensions, &[], &call, &host, &cancel, None, None, || {})
            .await
            .unwrap_err();
        assert_eq!(failure.status, ToolStatus::PermissionDenied);
        let approvals = host.0.lock().unwrap();
        assert_eq!(approvals.len(), 1);
        assert!(approvals[0].title.starts_with("Retry MCP tool publish"));
        assert!(
            approvals[0]
                .details
                .contains("may already have taken effect")
        );
    }

    #[tokio::test]
    async fn discovery_retries_one_timeout_and_reports_exhaustion() {
        let attempts = Cell::new(0);
        let timeout = Duration::from_secs(1);
        let value = discover(timeout, || {
            let attempt = attempts.get() + 1;
            attempts.set(attempt);
            future::ready(if attempt == 1 {
                Err(ServiceError::Timeout { timeout })
            } else {
                Ok("tools")
            })
        })
        .await
        .unwrap();
        assert_eq!(value, "tools");
        assert_eq!(attempts.get(), 2);

        attempts.set(0);
        let error = discover(timeout, || {
            attempts.set(attempts.get() + 1);
            future::ready(Err::<(), _>(ServiceError::Timeout { timeout }))
        })
        .await
        .unwrap_err();
        assert_eq!(error.status, ToolStatus::RetryableError);
        assert_eq!(attempts.get(), 2);

        attempts.set(0);
        let error = discover(timeout, || {
            attempts.set(attempts.get() + 1);
            future::ready(Err::<(), _>(ServiceError::UnexpectedResponse))
        })
        .await
        .unwrap_err();
        assert_eq!(error.status, ToolStatus::Failed);
        assert_eq!(attempts.get(), 1);
    }

    #[tokio::test]
    async fn remote_tool_error_is_observed_but_a_missing_response_is_unknown() {
        let cancel = CancellationToken::new();
        let revision = CancellationToken::new();
        let result = call_remote(
            Duration::from_secs(1),
            future::ready(Ok(CallToolResult::error(vec![ContentBlock::text(
                "write rejected",
            )]))),
            false,
            &cancel,
            &revision,
        )
        .await
        .unwrap_err();
        assert_eq!(result.status, ToolStatus::Failed);
        assert!(result.detail.contains("write rejected"));

        let result = call_remote(
            Duration::from_secs(1),
            future::ready(Err(ServiceError::TransportClosed)),
            false,
            &cancel,
            &revision,
        )
        .await
        .unwrap_err();
        assert_eq!(result.status, ToolStatus::OutcomeUnknown);

        let result = call_remote(
            Duration::from_secs(1),
            async {
                revision.cancel();
                future::pending().await
            },
            false,
            &cancel,
            &revision,
        )
        .await
        .unwrap_err();
        assert_eq!(result.status, ToolStatus::OutcomeUnknown);
    }
}
