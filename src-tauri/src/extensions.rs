mod personal;
mod install;
mod directory;
mod github;
pub use github::*;
pub use directory::*;
pub use install::*;
use personal::save_personal_skill;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{ErrorKind, Read},
    path::{Component, Path, PathBuf},
};

use harness_core::{Capability, CapabilityProfile, Extensions, LocalAgent, McpServer, McpTransport, Skill, SkillWorkflow};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tauri::State;
use tokio_util::sync::CancellationToken;

use crate::{AppState, pick_folder};

#[derive(Clone, Deserialize, Serialize)]
pub struct Installation {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    installed_digest: Option<String>,
    #[serde(default)]
    protected_mcp: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    personal_name: Option<String>,
    root: PathBuf,
    enabled: bool,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    disabled_servers: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    disabled_tools: BTreeMap<String, BTreeSet<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    name: String,
    display_name: Option<String>,
    description: Option<String>,
    version: Option<String>,
    #[serde(default)]
    skills: Paths,
    #[serde(default)]
    agents: Paths,
    mcp_servers: Option<Value>,
    hooks: Option<Value>,
}

#[derive(Default, Deserialize)]
#[serde(untagged)]
enum Paths {
    One(String),
    Multiple(Vec<String>),
    #[default]
    Empty,
}

impl Paths {
    fn paths(&self) -> &[String] {
        match self {
            Self::One(path) => std::slice::from_ref(path),
            Self::Multiple(paths) => paths,
            Self::Empty => &[],
        }
    }
}

#[derive(Deserialize)]
struct SkillMeta {
    name: String,
    description: String,
    #[serde(default)]
    harness_workflow: SkillWorkflow,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AgentMeta {
    name: String,
    description: String,
    tools: Option<Paths>,
    model: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginView {
    service: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    inspected_tools: Option<Vec<Value>>,
    installed: bool,
    folder: String,
    name: String,
    display_name: Option<String>,
    description: Option<String>,
    version: Option<String>,
    enabled: bool,
    skills: Vec<SkillView>,
    agents: Vec<AgentView>,
    servers: Vec<ServerView>,
    issues: Vec<String>,
}

#[derive(Serialize)]
struct SkillView {
    id: String,
    name: String,
    description: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AgentView {
    id: String,
    name: String,
    description: String,
    read_files: bool,
}

#[derive(Serialize)]
struct ServerView {
    destination: Option<String>,
    id: String,
    transport: &'static str,
    disabled_tools: BTreeSet<String>,
    label: String,
    profile: CapabilityProfile,
    enabled: bool,
}

struct Package {
    sources: std::collections::HashMap<String, String>,
    personal_revision: Option<String>,
    view: PluginView,
    skills: Vec<Skill>,
    agents: Vec<LocalAgent>,
    servers: Vec<McpServer>,
}

#[derive(Default, Deserialize)]
struct ServerConfig {
    #[serde(rename = "type")]
    transport: Option<String>,
    command: Option<String>,
    url: Option<String>,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
    #[serde(default)]
    headers: BTreeMap<String, String>,
    #[serde(rename = "harnessCapabilities")]
    capabilities: Option<CapabilityProfile>,
}

const MANIFEST: &str = ".claude-plugin/plugin.json";
const MAX_FILE: u64 = 256 * 1024;
const MAX_SKILL: u64 = 48 * 1024;
const MAX_PACKAGES: usize = 32;

#[tauri::command]
pub async fn read_plugin_skill(state: State<'_, AppState>, folder: String, id: String) -> Result<Value, String> {
    let entry = state.store.lock().expect("session state").plugins.iter()
        .find(|entry| entry.root.display().to_string() == folder)
        .cloned().ok_or("Plugin no longer installed.")?;
    tauri::async_runtime::spawn_blocking(move || {
        let package = inspect(&entry)?;
        let skill = package.skills.iter().find(|skill| skill.id == id).ok_or("Skill not found.")?;
        Ok(serde_json::json!({
            "instructions": skill.instructions,
            "source": package.sources.get(&id).ok_or("Missing SKILL.md")?,
            "description": skill.description,
            "revision": package.personal_revision
        }))
    }).await.map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn save_skill_proposal(state: State<'_, AppState>, draft: harness_core::SkillProposal) -> Result<(), String> {
    save_personal_skill(&state, &draft)
}

#[tauri::command]
pub async fn import_plugin(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<PluginView>, String> {
    let Some(folder) = pick_folder(&app).await? else {
        return Ok(None);
    };
    let root = folder.canonicalize().map_err(|error| error.to_string())?;
    if root.to_str().is_none() {
        return Err("The package path must be valid UTF-8.".into());
    }
    if let Ok(managed) = state.path.with_file_name("installed-plugins").canonicalize()
        && root.starts_with(managed)
    {
        return Err("Choose the original folder outside AnnaCode’s installed copies.".into());
    }
    let entry = Installation {
        protected_mcp: false, installed_digest: None,
        personal_name: None,
        root,
        enabled: false,
        disabled_servers: BTreeSet::new(),
        disabled_tools: Default::default(),
    };
    let mut package = inspect(&entry)?;
    let mut store = state.store.lock().expect("session state");
    if let Some(installed) = store.plugins.iter().find(|item| item.root == entry.root) {
        package.view.enabled = installed.enabled;
        for server in &mut package.view.servers {
            server.disabled_tools = installed.disabled_tools.get(&server.id).cloned().unwrap_or_default();
            server.enabled = !installed.disabled_servers.contains(&server.id);
        }
        return Ok(Some(package.view));
    }
    if store.plugins.len() >= MAX_PACKAGES {
        return Err("Remove one package before importing another.".into());
    }
    store.plugins.push(entry);
    if let Err(error) = state.save(&store) {
        store.plugins.pop();
        return Err(error);
    }
    Ok(Some(package.view))
}

#[tauri::command]
pub async fn list_plugins(state: State<'_, AppState>) -> Result<Vec<PluginView>, String> {
    let entries = state.store.lock().expect("session state").plugins.clone();
    tauri::async_runtime::spawn_blocking(move || {
        entries
            .iter()
            .map(|entry| {
                inspect(entry)
                    .map(|package| package.view)
                    .unwrap_or_else(|error| {
                        let mut view = empty_view(entry);
                        view.issues.push(error);
                        view
                    })
            })
            .collect()
    })
    .await
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn set_plugin_enabled(
    state: State<'_, AppState>,
    folder: String,
    enabled: bool,
) -> Result<(), String> {
    set_enabled(&state, folder, enabled)
}

fn set_enabled(state: &AppState, folder: String, enabled: bool) -> Result<(), String> {
    let mut store = state.store.lock().expect("session state");
    let index = store
        .plugins
        .iter()
        .position(|entry| entry.root == Path::new(&folder))
        .ok_or("Unknown package.")?;
    if store.plugins[index].enabled == enabled {
        return Ok(());
    }
    if enabled {
        inspect(&store.plugins[index])?;
    }
    store.plugins[index].enabled = enabled;
    if let Err(error) = state.save(&store) {
        store.plugins[index].enabled = !enabled;
        return Err(error);
    }
    if !enabled {
        state.invalidate_extensions(&store);
    }
    Ok(())
}

#[tauri::command]
pub async fn inspect_connector_tools(state: State<'_, AppState>, folder: String, server_id: String) -> Result<Vec<Value>, String> {
    let (server, revision) = {
        let store = state.store.lock().expect("session state");
        let entry = store.plugins.iter().find(|e| e.root == Path::new(&folder) && e.enabled
            && !e.disabled_servers.contains(&server_id)).ok_or("Enable the connector first.")?;
        let server = inspect(entry)?.servers.into_iter().find(|s| s.id == server_id).ok_or("Unknown server.")?;
        (server, state.extensions_revision.lock().expect("extension state").clone())
    };
    server.inspect_tools(revision).await
}

#[tauri::command]
pub fn set_connector_tool_enabled(state: State<'_, AppState>, folder: String, server_id: String, name: String, enabled: bool) -> Result<(), String> {
    update_tool_access(&state, folder, server_id, name, enabled)
}

fn update_tool_access(state: &AppState, folder: String, server_id: String, name: String, enabled: bool) -> Result<(), String> {
    let mut store = state.store.lock().expect("session state");
    let entry = store.plugins.iter_mut().find(|e| e.root == Path::new(&folder) && e.enabled).ok_or("Unknown or disabled package.")?;
    if name.is_empty() || name.len() > 1024 || !inspect(entry)?.servers.iter().any(|s| s.id == server_id) {
        return Err("Unknown server or invalid tool name.".into());
    }
    let previous = entry.disabled_tools.clone();
    let disabled = entry.disabled_tools.entry(server_id.clone()).or_default();
    if enabled { disabled.remove(&name); } else { disabled.insert(name); }
    if disabled.is_empty() { entry.disabled_tools.remove(&server_id); }
    if previous == entry.disabled_tools { return Ok(()); }
    if let Err(e) = state.save(&store) {
        store.plugins.iter_mut().find(|e| e.root == Path::new(&folder)).unwrap().disabled_tools = previous;
        return Err(e);
    }
    if !enabled { state.invalidate_extensions(&store); }
    Ok(())
}

#[tauri::command]
pub fn set_connector_enabled(
    state: State<'_, AppState>,
    folder: String,
    server_id: String,
    enabled: bool,
) -> Result<(), String> {
    update_connector(&state, &folder, &server_id, enabled)
}

fn update_connector(state: &AppState, folder: &str, server_id: &str, enabled: bool) -> Result<(), String> {
    let mut store = state.store.lock().expect("session state");
    let index = store.plugins.iter().position(|entry| entry.root == Path::new(folder))
        .ok_or("Unknown package.")?;
    let entry = &mut store.plugins[index];
    if !entry.enabled {
        return Err("Enable the plugin before changing access to its connectors.".into());
    }
    let package = inspect(entry)?;
    if !package.view.servers.iter().any(|server| server.id == server_id) {
        return Err("This connector is unavailable.".into());
    }
    let previous = entry.disabled_servers.clone();
    if enabled {
        entry.disabled_servers.remove(server_id);
    } else {
        // Remove entries for connectors removed by a manifest update.
        entry.disabled_servers.retain(|id| package.view.servers.iter().any(|server| server.id == *id));
        entry.disabled_servers.insert(server_id.to_owned());
    }
    if entry.disabled_servers == previous {
        return Ok(());
    }
    if let Err(error) = state.save(&store) {
        store.plugins[index].disabled_servers = previous;
        return Err(error);
    }
    if !enabled {
        state.invalidate_extensions(&store);
    }
    Ok(())
}

#[tauri::command]
pub fn remove_plugin(state: State<'_, AppState>, folder: String) -> Result<(), String> {
    remove_registered(&state, folder)
}

fn remove_registered(state: &AppState, folder: String) -> Result<(), String> {
    let mut store = state.store.lock().expect("session state");
    let index = store
        .plugins
        .iter()
        .position(|entry| entry.root == Path::new(&folder))
        .ok_or("Unknown package.")?;
    let entry = store.plugins.remove(index);
    let _vault = directory::VAULT.lock().expect("MCP vault");
    let backup = if entry.protected_mcp {
        match install::optional_servers(&entry.root).and_then(|data| install::forget(&entry.root).map(|_| data)) {
            Ok(data) => data,
            Err(e) => { store.plugins.insert(index, entry); return Err(e); }
        }
    } else { None };
    if let Err(error) = state.save(&store) {
        let restored = backup.map(|data| install::save_servers(&entry.root, &data)).transpose();
        store.plugins.insert(index, entry);
        restored?;
        return Err(error);
    }
    if entry.enabled {
        state.invalidate_extensions(&store);
    }
    if entry.installed_digest.is_some() {
        install::remove_copy(state, &entry.root)?;
    }
    Ok(())
}

pub fn turn_extensions(
    entries: Vec<Installation>,
    revision: CancellationToken,
    selected_skill: Option<String>,
    chat_only: bool,
) -> Extensions {
    let mut extensions = Extensions {
        selected_skill,
        revision,
        chat_only,
        source_routing: !chat_only,
        defer_builtin_tools: !chat_only,
        ..Extensions::default()
    };
    if chat_only && extensions.selected_skill.is_none() {
        return extensions;
    }
    for entry in &entries {
        if let Ok(package) = inspect(entry) {
            extensions
                .capabilities
                .extend(package.view.servers.into_iter().map(|server| Capability {
                    id: server.id,
                    label: server.label,
                    profile: server.profile,
                    enabled: entry.enabled && server.enabled,
                }));
            if entry.enabled {
                if let (Some(revision), Some(skill)) = (package.personal_revision, package.skills.first()) {
                    extensions.personal_skill_revisions.insert(skill.id.clone(), revision);
                }
                extensions.disabled_tools.extend(entry.disabled_tools.clone());
                extensions.skills.extend(package.skills);
                extensions.local_agents.extend(package.agents);
                extensions.servers.extend(package.servers.into_iter()
                    .filter(|server| !entry.disabled_servers.contains(&server.id)));
            }
        }
    }
    if !chat_only {
        extensions.skills.extend([
            Skill {
                id: "builtin:excel".into(),
                description: "Assemble an Excel workbook from collected data.".into(),
                instructions: "Use the prepared data to design named sheets with one header row per table and typed numeric and date values. Use formulas for derived values and check their totals. Write and open a real XLSX if a capable editor is available. If no editor can produce it, report the limitation and keep the requested format.".into(),
                workflow: SkillWorkflow::Assembly { formats: vec!["xlsx".into()] },
            },
            Skill {
                id: "builtin:slides".into(),
                description: "Assemble a PowerPoint deck from collected material.".into(),
                instructions: "Use the prepared evidence to build a deck with one main point per slide, readable titles and a clear sequence. Cite evidence where used and inspect the exported slides for clipped text. Write a real PPTX through a capable editor or report that the requested file could not be created.".into(),
                workflow: SkillWorkflow::Assembly { formats: vec!["pptx".into()] },
            },
            Skill {
                id: "builtin:document".into(),
                description: "Fill a new Word document after creating the section outline.".into(),
                instructions: "Use fill_document_outline with the route_id, the requested .docx filename and one body string per prepared section in order. The writer inserts the section headings. Supply a title only when useful. Use the writer's verification result before reporting completion.".into(),
                workflow: SkillWorkflow::AfterOutline { formats: vec!["docx".into()] },
            },
        ]);
    }
    extensions
}

fn empty_view(entry: &Installation) -> PluginView {
    PluginView {
        installed: entry.installed_digest.is_some(),
        inspected_tools: None,
        service: entry.installed_digest.as_deref().and_then(|d| d.strip_prefix("service:")).map(str::to_owned),
        folder: entry.root.display().to_string(),
        enabled: entry.enabled,
        name: entry
            .root
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into(),
        display_name: None,
        description: None,
        version: None,
        skills: vec![],
        agents: vec![],
        servers: vec![],
        issues: vec![],
    }
}

fn inspect(entry: &Installation) -> Result<Package, String> {
    let root = &entry.root;
    if root.canonicalize().ok().as_ref() != Some(root) || !root.is_dir() {
        return Err("The package folder moved or is unavailable.".into());
    }
    let mut view = empty_view(entry);
    let mut skills = Vec::new();
    let mut sources = std::collections::HashMap::new();
    let mut local_agents = Vec::new();
    let mut servers = Vec::new();
    let mut personal_revision = None;
    let source = if entry.personal_name.is_some() { None } else { read_optional(root, Path::new(MANIFEST), MAX_FILE)? };
    if let Some(source) = source {
        let manifest: Manifest = serde_json::from_str(&source)
            .map_err(|error| format!("Invalid plugin manifest: {error}"))?;
        if !valid_name(&manifest.name) {
            return Err(
                "The plugin name must contain only letters, numbers, dashes, underscores or dots."
                    .into(),
            );
        }
        view.name = manifest.name;
        view.display_name = manifest.display_name;
        view.description = manifest.description;
        view.version = manifest.version;
        let identity = namespace(root, &view.name);

        let mut files = skill_files(root, Path::new("skills"), &mut view.issues);
        for path in manifest.skills.paths() {
            if files.len() >= 32 {
                break;
            }
            files.extend(skill_files(root, Path::new(path), &mut view.issues));
        }
        files.sort();
        files.dedup();
        for path in files.iter().take(32) {
            match load_skill(root, path, &identity) {
                Ok((metadata, skill, source))
                    if !skills
                        .iter()
                        .any(|existing: &Skill| existing.id == skill.id) =>
                {
                    sources.insert(skill.id.clone(), source);
                    view.skills.push(metadata);
                    skills.push(skill);
                }
                Ok(_) => view
                    .issues
                    .push(format!("Duplicate skill in {}.", path.display())),
                Err(error) => view.issues.push(format!("{}: {error}", path.display())),
            }
        }

        let mut agents = agent_files(root, Path::new("agents"), &mut view.issues);
        for path in manifest.agents.paths().iter().take(32) {
            agents.extend(agent_files(root, Path::new(path), &mut view.issues));
        }
        agents.sort();
        agents.dedup();
        for path in agents.iter().take(32) {
            match load_agent(root, path, &identity) {
                Ok((metadata, agent)) if !local_agents.iter().any(|other: &LocalAgent| other.id == agent.id) => {
                    view.agents.push(metadata);
                    local_agents.push(agent);
                }
                Ok(_) => view.issues.push(format!("Duplicate agent in {}.", path.display())),
                Err(error) => view.issues.push(format!("{}: {error}", path.display())),
            }
        }
        let managed = if entry.protected_mcp {
            // Includes older public installations saved in Keychain.
            Some(install::read_servers(root)?)
        } else if let Some(id) = view.service.as_deref() {
            let config = directory::public_config(id).ok_or("Reconnect this service from Plugins.")?;
            Some(serde_json::json!({(id): config}))
        } else {
            None
        };
        load_servers(
            managed,
            root,
            &identity,
            manifest.mcp_servers.as_ref(),
            &mut view,
            &mut servers,
        );
        if manifest.hooks.is_some() || root.join("hooks/hooks.json").exists() {
            view.issues.push(
                "This package also contains Claude Code hooks, which require its hook runtime."
                    .into(),
            );
        }
    } else {
        let path = PathBuf::from("SKILL.md");
        let text = read_optional(root, &path, MAX_SKILL)?
            .ok_or("Choose a folder with .claude-plugin/plugin.json or SKILL.md.")?;
        let (meta, instructions) = parse_skill(&text)?;
        view.name = meta.name.clone();
        view.description = Some(meta.description.clone());
        let identity = if let Some(name) = &entry.personal_name {
            if name != &meta.name { return Err("Personal skill name differs from its registration.".into()); }
            personal_revision = Some(format!("{:x}", Sha256::digest(text.as_bytes())));
            view.display_name = Some(format!("{} · Personal skill", meta.name));
            "personal".to_string()
        } else { namespace(root, &view.name) };
        let (mut metadata, mut skill) = make_skill(meta, instructions, &identity);
        if entry.personal_name.is_some() {
            skill.description = view.description.clone().unwrap_or_default();
            metadata.description = skill.description.clone();
        }
        sources.insert(skill.id.clone(), text);
        view.skills.push(metadata);
        skills.push(skill);
    }
    for server in &mut view.servers {
        server.disabled_tools = entry.disabled_tools.get(&server.id).cloned().unwrap_or_default();
        server.enabled = !entry.disabled_servers.contains(&server.id);
    }
    Ok(Package {
        sources,
        personal_revision,
        view,
        skills,
        agents: local_agents,
        servers,
    })
}

fn namespace(root: &Path, name: &str) -> String {
    let hash = format!("{:x}", Sha256::digest(root.to_string_lossy().as_bytes()));
    format!("{name}-{}", &hash[..12])
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 100
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

fn relative_component(relative: &Path) -> bool {
    !relative.as_os_str().is_empty()
        && relative
            .components()
            .all(|part| matches!(part, Component::Normal(_) | Component::CurDir))
}

fn resolve(root: &Path, relative: &Path) -> Result<PathBuf, String> {
    if !relative_component(relative) {
        return Err("Expected a path inside the imported folder.".into());
    }
    let path = root
        .join(relative)
        .canonicalize()
        .map_err(|error| error.to_string())?;
    if !path.starts_with(root) {
        return Err("The component points outside the imported folder.".into());
    }
    Ok(path)
}

fn read_optional(root: &Path, relative: &Path, max: u64) -> Result<Option<String>, String> {
    if !relative_component(relative) {
        return Err("Expected a path inside the imported folder.".into());
    }
    match fs::symlink_metadata(root.join(relative)) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.to_string()),
        Ok(_) => {}
    }
    let path = resolve(root, relative)?;
    let meta = fs::metadata(&path).map_err(|error| error.to_string())?;
    if !meta.is_file() || meta.len() > max {
        return Err(format!(
            "Expected a regular file of up to {} KiB.",
            max / 1024
        ));
    }
    let file = File::open(path).map_err(|error| error.to_string())?;
    let mut text = String::new();
    file.take(max + 1)
        .read_to_string(&mut text)
        .map_err(|error| error.to_string())?;
    if text.len() as u64 > max {
        return Err("The file is too large.".into());
    }
    Ok(Some(text))
}

fn listed_files(
    root: &Path,
    relative: &Path,
    extension: &str,
    issues: &mut Vec<String>,
) -> Vec<PathBuf> {
    if !relative_component(relative) {
        issues.push("Expected a component path inside the imported folder.".into());
        return Vec::new();
    }
    if !root.join(relative).exists() {
        return Vec::new();
    }
    let Ok(path) = resolve(root, relative) else {
        issues.push(format!(
            "Unsupported component path {}.",
            relative.display()
        ));
        return Vec::new();
    };
    if path.is_file() && path.extension().and_then(|ext| ext.to_str()) == Some(extension) {
        return vec![relative.to_owned()];
    }
    let Ok(files) = fs::read_dir(path) else {
        issues.push(format!("Cannot list {}.", relative.display()));
        return Vec::new();
    };
    files
        .take(256)
        .filter_map(|file| Some(relative.join(file.ok()?.file_name())))
        .collect()
}

fn skill_files(root: &Path, relative: &Path, issues: &mut Vec<String>) -> Vec<PathBuf> {
    if relative_component(relative)
        && resolve(root, &relative.join("SKILL.md")).is_ok_and(|path| path.is_file())
    {
        return vec![relative.join("SKILL.md")];
    }
    listed_files(root, relative, "md", issues)
        .into_iter()
        .filter_map(|child| {
            if child.file_name()?.to_str()? == "SKILL.md" {
                Some(child)
            } else if root.join(&child).is_dir() && root.join(&child).join("SKILL.md").exists() {
                Some(child.join("SKILL.md"))
            } else {
                None
            }
        })
        .collect()
}

fn agent_files(root: &Path, relative: &Path, issues: &mut Vec<String>) -> Vec<PathBuf> {
    listed_files(root, relative, "md", issues)
        .into_iter()
        .filter(|file| {
            file.extension().is_some_and(|ext| ext == "md")
                && resolve(root, file).is_ok_and(|path| path.is_file())
        })
        .collect()
}

fn load_agent(root: &Path, path: &Path, identity: &str) -> Result<(AgentView, LocalAgent), String> {
    let source = read_optional(root, path, MAX_SKILL)?.ok_or("Agent file not found.")?;
    let source = source.replace("\r\n", "\n");
    let (meta, instructions) = if let Some(frontmatter) = source.strip_prefix("---\n") {
        let (header, body) = frontmatter.split_once("\n---\n").ok_or("Missing end of agent frontmatter.")?;
        let meta = yaml_serde::from_str::<AgentMeta>(header)
            .map_err(|_| "Invalid agent metadata. Supported fields are name, description, tools and model.")?;
        (meta, body.trim())
    } else {
        let name = path.file_stem().and_then(|value| value.to_str()).ok_or("Invalid agent filename.")?;
        (AgentMeta { name: name.into(), description: "Local agent".into(), tools: None, model: None }, source.trim())
    };
    if !valid_name(&meta.name) || meta.description.trim().is_empty() || instructions.is_empty() {
        return Err("An agent needs a valid name, a description and instructions.".into());
    }
    if meta.model.as_deref().is_some_and(|model| model != "inherit") {
        return Err("Set model to inherit to use the session's selected model.".into());
    }
    let mut read_files = meta.tools.is_none();
    if let Some(tools) = &meta.tools {
        for tool in tools.paths().iter().flat_map(|item| item.split(',')).map(str::trim) {
            match tool {
                "Read" | "read_file" => read_files = true,
                _ => return Err(format!("Unsupported agent tool {tool:?}. Use Read or an empty list.")),
            }
        }
    }
    let id = format!("{identity}:agent:{}", meta.name);
    let view = AgentView { id: id.clone(), name: meta.name.clone(), description: meta.description.trim().chars().take(320).collect(), read_files };
    Ok((view, LocalAgent { id, name: meta.name, instructions: instructions.into(), read_files }))
}

fn parse_skill(text: &str) -> Result<(SkillMeta, String), String> {
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return Err("SKILL.md needs YAML frontmatter with a name and description.".into());
    }
    let mut yaml = String::new();
    loop {
        let line = lines.next().ok_or("Missing end of skill frontmatter.")?;
        if line.trim() == "---" {
            break;
        }
        yaml.push_str(line);
        yaml.push('\n');
    }
    let meta: SkillMeta =
        yaml_serde::from_str(&yaml).map_err(|_| "Invalid YAML skill metadata.")?;
    if !valid_name(&meta.name) || meta.description.trim().is_empty() {
        return Err("A skill needs a valid name and a description.".into());
    }
    let formats = meta.harness_workflow.formats();
    if meta.harness_workflow != SkillWorkflow::Research
        && (formats.is_empty() || formats.iter().any(|format| {
            format.is_empty() || format.len() > 16
                || !format.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        }))
    {
        return Err("A staged skill needs lowercase result formats without a dot.".into());
    }
    let body = lines.collect::<Vec<_>>().join("\n");
    if body.trim().is_empty() {
        return Err("The skill has no instructions.".into());
    }
    Ok((meta, body))
}

fn load_skill(root: &Path, path: &Path, identity: &str) -> Result<(SkillView, Skill, String), String> {
    let text = read_optional(root, path, MAX_SKILL)?.ok_or("Skill file not found.")?;
    let (meta, instructions) = parse_skill(&text)?;
    let (metadata, skill) = make_skill(meta, instructions, identity);
    Ok((metadata, skill, text))
}

fn make_skill(meta: SkillMeta, instructions: String, identity: &str) -> (SkillView, Skill) {
    let id = format!("{identity}:{}", meta.name);
    let description: String = meta
        .description
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(320)
        .collect();
    (
        SkillView {
            id: id.clone(),
            name: meta.name,
            description: description.clone(),
        },
        Skill {
            id,
            description,
            instructions,
            workflow: meta.harness_workflow,
        },
    )
}

fn load_servers(
    secured: Option<Value>,
    root: &Path,
    identity: &str,
    location: Option<&Value>,
    view: &mut PluginView,
    output: &mut Vec<McpServer>,
) {
    let mut merged = BTreeMap::<String, Value>::new();
    if let Some(value) = secured {
        merge_servers(value, &mut merged, &mut view.issues);
    } else {
        if let Ok(Some(value)) =
            read_mcp_file(root, ".mcp.json").map_err(|error| view.issues.push(error))
        {
            merge_servers(value, &mut merged, &mut view.issues);
        }
        if let Some(value) = location {
            let items = value
                .as_array()
                .cloned()
                .unwrap_or_else(|| vec![value.clone()]);
            for item in items.into_iter().take(8) {
                if let Some(path) = item.as_str() {
                    match read_mcp_file(root, path) {
                        Ok(Some(value)) => merge_servers(value, &mut merged, &mut view.issues),
                        Ok(None) => view
                            .issues
                            .push(format!("{path}: MCP configuration file not found.")),
                        Err(error) => view.issues.push(error),
                    }
                } else {
                    merge_servers(item, &mut merged, &mut view.issues);
                }
            }
        }
    }
    for (name, value) in merged.into_iter().take(16) {
        let result = if valid_name(&name) {
            serde_json::from_value(value)
                .map_err(|_| "Invalid MCP configuration.".to_owned())
                .and_then(|mut config: ServerConfig| {
                    let mut profile = config
                        .capabilities
                        .take()
                        .unwrap_or_else(Capability::connector_profile);
                    if profile.operations.is_empty()
                        || profile.operations.len() > 8
                        || profile.aliases.len() > 12
                        || profile.aliases.iter().any(|alias| {
                            alias.trim().is_empty()
                                || alias.chars().count() > 100
                                || alias.chars().any(char::is_control)
                        })
                    {
                        return Err("Invalid harnessCapabilities operations or aliases.".into());
                    }
                    if !profile.browser_tools.is_empty()
                        && (profile.kind != harness_core::CapabilityKind::Browser
                            || profile.browser_tools.len() > 64
                            || profile.browser_tools.iter().any(|(tool, operation)| {
                                !valid_name(tool) || !profile.operations.contains(operation)
                                    || matches!(operation, harness_core::Operation::SignIn | harness_core::Operation::Weather)
                            }))
                    {
                        return Err("Invalid harnessCapabilities browser_tools mapping.".into());
                    }
                    if let Some(binding) = &profile.file_write
                        && (profile.kind != harness_core::CapabilityKind::Connector
                            || !valid_name(&binding.tool) || !valid_name(&binding.destination_arg)
                            || binding.revision_arg.as_ref().is_some_and(|arg| !valid_name(arg)
                                || arg == &binding.destination_arg || arg == "attachment_id"
                                || binding.base64_arg.as_ref() == Some(arg)
                                || !profile.operations.contains(&harness_core::Operation::Read)
                                || !profile.operations.contains(&harness_core::Operation::Write)
                                || binding.read_back.as_ref().is_none_or(|read| !valid_name(&read.tool)
                                    || !valid_name(&read.target_arg) || read.tool == binding.tool))
                            || binding.base64_arg.as_ref().is_some_and(|arg| !valid_name(arg)
                                || arg == &binding.destination_arg || arg == "attachment_id" || binding.destination_arg == "attachment_id"))
                    {
                        return Err("file_write requires a connector and valid tool and destination argument names.".into());
                    }
                    let native_app = profile.kind == harness_core::CapabilityKind::NativeApp;
                    let declares_native_tools = !profile.native_tools.is_empty();
                    if native_app != declares_native_tools || profile.native_tools.len() > 64
                        || profile.native_tools.iter().any(|(tool, op)| !valid_name(tool)
                            || !profile.operations.contains(op)
                            || matches!(op, harness_core::Operation::SignIn | harness_core::Operation::Weather))
                    {
                        return Err("Invalid harnessCapabilities native_tools mapping.".into());
                    }
                    profile.aliases.push(view.name.clone());
                    if let Some(label) = &view.display_name
                        && !label.trim().is_empty()
                        && label.chars().count() <= 100
                        && !label.chars().any(char::is_control)
                    {
                        profile.aliases.push(label.clone());
                    }
                    let transport = server_transport(config, root)?;
                    let transport = if let Some(id) = view.service.as_deref() {
                        directory::bind(id, root, transport)?
                    } else { transport };
                    Ok((transport, profile))
                })
        } else {
            Err("Invalid server name.".into())
        };
        match result {
            Ok((transport, profile)) => {
                let id = format!("{identity}:{name}");
                // Do not expose arguments, environment variables, headers or URL paths.
                let destination = match &transport {
                    McpTransport::Stdio { command, .. } => Path::new(command).file_name()
                        .and_then(|name| name.to_str()).filter(|name| valid_name(name)).map(str::to_owned),
                    McpTransport::Http { url, .. } | McpTransport::OAuth { url, .. } => reqwest::Url::parse(url).ok()
                        .map(|parsed| parsed.origin().ascii_serialization()),
                };
                view.servers.push(ServerView {
                    destination,
                    id: id.clone(),
                    disabled_tools: Default::default(),
                    label: name,
                    profile,
                    enabled: true,
                    transport: match transport {
                        McpTransport::Stdio { .. } => "stdio",
                        McpTransport::Http { .. } | McpTransport::OAuth { .. } => "http",
                    },
                });
                output.push(McpServer {
                    id,
                    root: root.to_owned(),
                    transport,
                });
            }
            Err(error) => view.issues.push(format!("MCP {name}: {error}")),
        }
    }
}

fn read_mcp_file(root: &Path, path: &str) -> Result<Option<Value>, String> {
    let source = read_optional(root, Path::new(path), MAX_FILE)
        .map_err(|error| format!("{path}: {error}"))?;
    source
        .map(|source| {
            serde_json::from_str(&source).map_err(|_| format!("{path}: Invalid MCP JSON."))
        })
        .transpose()
}

fn merge_servers(value: Value, output: &mut BTreeMap<String, Value>, issues: &mut Vec<String>) {
    let map = value.get("mcpServers").unwrap_or(&value);
    if let Some(entries) = map.as_object() {
        output.extend(
            entries
                .iter()
                .map(|(key, value)| (key.clone(), value.clone())),
        );
    } else {
        issues.push("MCP configuration must contain a server map.".into());
    }
}

fn expand(value: String, root: &Path) -> Result<String, String> {
    let value = value.replace("${CLAUDE_PLUGIN_ROOT}", &root.to_string_lossy());
    if value.contains("${") {
        Err("Only the CLAUDE_PLUGIN_ROOT substitution is supported in MCP configuration.".into())
    } else {
        Ok(value)
    }
}

fn server_transport(config: ServerConfig, root: &Path) -> Result<McpTransport, String> {
    match config
        .transport
        .as_deref()
        .unwrap_or(if config.command.is_some() {
            "stdio"
        } else {
            "http"
        }) {
        "stdio" => {
            let command = expand(
                config
                    .command
                    .filter(|value| !value.trim().is_empty())
                    .ok_or("Missing stdio command.")?,
                root,
            )?;
            let args = config
                .args
                .into_iter()
                .map(|arg| expand(arg, root))
                .collect::<Result<_, _>>()?;
            let env = config
                .env
                .into_iter()
                .map(|(key, value)| Ok((key, expand(value, root)?)))
                .collect::<Result<_, String>>()?;
            Ok(McpTransport::Stdio { command, args, env })
        }
        "http" | "streamable-http" => {
            let url = expand(config.url.ok_or("Missing HTTP address.")?, root)?;
            let url = reqwest::Url::parse(&url).map_err(|_| "Invalid HTTP address.")?;
            if !matches!(url.scheme(), "http" | "https")
                || url.host().is_none()
                || !url.username().is_empty()
                || url.password().is_some()
                || url.fragment().is_some()
                || url.query().is_some()
            {
                return Err(
                    "Expected an HTTP(S) URL without embedded credentials, query, or fragment."
                        .into(),
                );
            }
            if url.scheme() != "https"
                && !config.headers.is_empty()
                && !url.host_str().is_some_and(|host| {
                    host == "localhost"
                        || host
                            .trim_matches(['[', ']'])
                            .parse::<std::net::IpAddr>()
                            .is_ok_and(|ip| ip.is_loopback())
                })
            {
                return Err("Use HTTPS for remote MCP servers with configured headers.".into());
            }
            let headers = config
                .headers
                .into_iter()
                .map(|(key, value)| Ok((key, expand(value, root)?)))
                .collect::<Result<_, String>>()?;
            Ok(McpTransport::Http {
                url: url.into(),
                headers,
            })
        }
        _ => {
            Err("This transport requires another MCP client. Use stdio or Streamable HTTP.".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SKILL_TEXT: &str = "---\nname: dev-note\ndescription: >-\n  Writes a short\n  development note.\n---\nUse the note template.";

    #[test]
    fn skill_frontmatter_declares_loading_phase() {
        let source = "---\nname: tables\ndescription: Build a table\nharness_workflow:\n  phase: assembly\n  formats: [xlsx]\n---\nUse the input figures.";
        let (meta, instructions) = parse_skill(source).unwrap();
        let (_, skill) = make_skill(meta, instructions, "test");
        assert_eq!(skill.workflow, SkillWorkflow::Assembly { formats: vec!["xlsx".into()] });
        assert!(parse_skill(&source.replace("[xlsx]", "[.xlsx]")).is_err());
        assert!(parse_skill(&source.replace("[xlsx]", "[]")).is_err());
        assert_eq!(parse_skill(SKILL_TEXT).unwrap().0.harness_workflow, SkillWorkflow::Research);
    }

    #[tokio::test]
    #[ignore = "requires local Ollama"]
    async fn local_model_loads_editor_skills_at_the_right_stage() {
        use harness_core::{
            ArtifactCheckStatus, Event, Host, OpenAiProvider, Permission, ToolStatus, TurnInput,
            Workspace, run_session,
        };
        use std::sync::Mutex;

        #[derive(Default)]
        struct Trace(Mutex<Vec<Event>>);
        impl Host for Trace {
            fn emit(&self, event: Event) {
                self.0.lock().unwrap().push(event);
            }
            async fn approve(&self, _: Permission) -> bool {
                panic!("Chat output needs no permission request");
            }
        }

        let provider = OpenAiProvider::new("http://127.0.0.1:11434/v1", "qwen3:4b-instruct").unwrap();
        for (format, prompt, skill_id) in [
            ("xlsx", "Создай Excel-файл .xlsx с выручкой за январь 120 и февраль 180. Все цифры уже здесь.", "builtin:excel"),
            ("pptx", "Сделай презентацию .pptx о результатах теста. Проверили 20 заявок, 18 прошли, у двух не хватило адреса. Все материалы уже здесь.", "builtin:slides"),
            ("docx", "Создай файл summary.docx. Первый раздел «Итоги» с текстом «Проверили 20 заявок». Второй раздел «Дальше» с текстом «Уточнить два адреса».", "builtin:document"),
        ] {
            if std::env::var("HARNESS_TEST_EDITOR_FORMAT").is_ok_and(|selected| selected != format) {
                continue;
            }
            let directory = tempfile::tempdir().unwrap();
            let trace = Trace::default();
            let mut extensions = turn_extensions(vec![], CancellationToken::new(), None, false);
            extensions.artifact_workspace = Some(Workspace::open(directory.path()).unwrap());
            let output = run_session(
                &provider, None, &[], TurnInput { id: format.into(), prompt: prompt.into(), plan: false },
                &trace, CancellationToken::new(), extensions,
            ).await;
            let events = trace.0.into_inner().unwrap();
            for event in &events {
                if matches!(event, Event::ToolStarted { .. } | Event::ToolFinished { .. } | Event::ArtifactChecked { .. }) {
                    println!("{}", serde_json::to_string(event).unwrap());
                }
            }
            output.unwrap_or_else(|error| panic!("{format}: {error}"));
            let successful = |tool: &str| events.iter().position(|event| matches!(event,
                Event::ToolFinished { name, status: ToolStatus::Succeeded, .. } if name == tool
            )).unwrap_or_else(|| panic!("expected successful {tool} for {format}"));
            let route = successful("route_result");
            let prepare = successful(if format == "docx" { "prepare_document_outline" } else { "prepare_skill" });
            let read = successful("read_skill");
            assert!(route < prepare && prepare < read);
            assert!(matches!(&events[read], Event::ToolFinished { result, .. } if result.contains(skill_id)));
            if format == "docx" {
                assert!(read < successful("fill_document_outline"));
                assert!(events.iter().any(|event| matches!(event,
                    Event::ArtifactChecked { path, status: ArtifactCheckStatus::Passed, .. } if path == "summary.docx"
                )));
                assert!(directory.path().join(harness_core::ARTIFACT_DIRECTORY).join("summary.docx").is_file());
            }
        }
    }

    #[test]
    fn imports_file_destination_bindings_for_read_and_write_profiles() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().canonicalize().unwrap();
        fs::create_dir_all(root.join(".claude-plugin")).unwrap();
        let server = |op, argument| json!({
            "type":"http","url":"https://example.test/files",
            "harnessCapabilities":{"kind":"connector","operations":[op],
                "file_write":{"tool":"put_file","destination_arg":argument}}
        });
        fs::write(root.join(MANIFEST), json!({"name":"file-fixture","mcpServers":{
            "inbox":server("read","path"),"output":server("write","path"),"invalid":server("write","")
        }}).to_string()).unwrap();
        let entry = Installation { protected_mcp: false, installed_digest: None, root, personal_name: None, enabled: true, disabled_servers: Default::default(), disabled_tools: Default::default() };
        let package = inspect(&entry).unwrap();
        assert!(package.view.issues.iter().any(|issue| issue.contains("file_write")));
        let runtime = turn_extensions(vec![entry], CancellationToken::new(), None, false);
        assert_eq!(runtime.capabilities.len(), 2);
        for capability in runtime.capabilities {
            let binding = capability.profile.file_write.unwrap();
            assert_eq!((binding.tool.as_str(), binding.destination_arg.as_str()), ("put_file", "path"));
        }
    }

    #[test]
    fn imports_only_native_adapters_with_matching_operation_mappings() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().canonicalize().unwrap();
        fs::create_dir_all(root.join(".claude-plugin")).unwrap();
        let server = |operation: &str| json!({
            "type":"http","url":"https://example.test/mcp",
            "harnessCapabilities":{"kind":"native_app","aliases":["Notes"],
                "operations":["read"],"native_tools":{"read_window":operation}}
        });
        fs::write(root.join(MANIFEST), json!({"name":"desktop-fixture","mcpServers":{
            "valid":server("read"),"invalid":server("write")
        }}).to_string()).unwrap();
        let entry = Installation { protected_mcp: false, installed_digest: None, root, personal_name: None, enabled: true, disabled_servers: Default::default(), disabled_tools: Default::default() };
        let package = inspect(&entry).unwrap();
        assert!(package.view.issues.iter().any(|issue| issue.contains("native_tools")));
        let runtime = turn_extensions(vec![entry], CancellationToken::new(), None, false);
        assert_eq!(runtime.servers.len(), 1);
        let [app] = runtime.capabilities.as_slice() else { panic!("expected one native adapter") };
        assert_eq!(app.profile.kind, harness_core::CapabilityKind::NativeApp);
        assert!(app.enabled && app.profile.aliases.iter().any(|alias| alias == "Notes"));
        assert_eq!(app.profile.native_tools.get("read_window"), Some(&harness_core::Operation::Read));
    }

    #[test]
    fn reads_package_components_and_keeps_disabled_extensions_out_of_turns() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().canonicalize().unwrap();
        fs::create_dir_all(root.join(".claude-plugin")).unwrap();
        fs::create_dir_all(root.join("skills/dev-note")).unwrap();
        fs::create_dir(root.join("agents")).unwrap();
        fs::write(root.join("skills/dev-note/SKILL.md"), SKILL_TEXT).unwrap();
        fs::write(root.join("agents/helper.md"), "Helper definition").unwrap();
        fs::write(
            root.join(MANIFEST),
            json!({
                "name":"demo",
                "mcpServers":{"remote":{"type":"http","url":"https://example.test/mcp",
                    "harnessCapabilities":{"kind":"web","operations":["search","read"],"aliases":["Research"]}}}
            })
            .to_string(),
        )
        .unwrap();
        fs::write(
            root.join(".mcp.json"),
            json!({"mcpServers":{
                "local":{"command":"node","args":["${CLAUDE_PLUGIN_ROOT}/server.js"]},
                "legacy":{"type":"sse","url":"https://example.test/sse"}
            }})
            .to_string(),
        )
        .unwrap();

        let mut entry = Installation {
            protected_mcp: false, installed_digest: None,
            personal_name: None,
            root,
            enabled: false,
            disabled_servers: BTreeSet::new(),
            disabled_tools: Default::default(),
        };
        let package = inspect(&entry).unwrap();
        assert_eq!(package.view.agents.iter().map(|agent| agent.name.as_str()).collect::<Vec<_>>(), ["helper"]);
        assert_eq!(package.agents[0].instructions, "Helper definition");
        assert_eq!(
            package.view.skills[0].description,
            "Writes a short development note."
        );
        assert_eq!(package.view.servers.len(), 2);
        assert!(
            package
                .view
                .issues
                .iter()
                .any(|message| message.starts_with("MCP legacy:"))
        );
        let runtime = turn_extensions(vec![entry.clone()], CancellationToken::new(), None, false);
        assert!(runtime.skills.iter().all(|skill| skill.id.starts_with("builtin:")));
        assert!(runtime.servers.is_empty());
        assert_eq!(runtime.capabilities.len(), 2);
        assert!(
            runtime
                .capabilities
                .iter()
                .all(|capability| !capability.enabled)
        );

        entry.enabled = true;
        let runtime = turn_extensions(vec![entry], CancellationToken::new(), None, false);
        assert_eq!(runtime.skills[0].instructions, "Use the note template.");
        assert_eq!(runtime.servers.len(), 2);
        let web = runtime
            .capabilities
            .iter()
            .find(|capability| capability.label == "remote")
            .unwrap();
        assert!(web.enabled);
        assert_eq!(web.profile.kind, harness_core::CapabilityKind::Web);
        assert!(
            web.profile
                .operations
                .contains(&harness_core::Operation::Search)
        );
        assert!(web.profile.aliases.iter().any(|alias| alias == "Research"));
    }

    #[test]
    fn agent_frontmatter_controls_local_tools() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().canonicalize().unwrap();
        let path = Path::new("review.md");
        let write = |tools: &str| fs::write(root.join(path), format!(
            "---\nname: review\ndescription: Check project files\ntools: {tools}\nmodel: inherit\n---\nReturn evidence."
        )).unwrap();
        write("[Read]");
        let (view, agent) = load_agent(&root, path, "fixture").unwrap();
        assert_eq!(view.id, "fixture:agent:review");
        assert!(agent.read_files);
        assert_eq!(agent.instructions, "Return evidence.");
        write("[]");
        assert!(!load_agent(&root, path, "fixture").unwrap().1.read_files);
        write("[Bash]");
        assert!(load_agent(&root, path, "fixture").err().unwrap().contains("Unsupported agent tool"));
    }

    #[test]
    fn connector_access_persists_without_disabling_sibling_servers_or_skills() {
        let directory = tempfile::tempdir().unwrap();
        let data = directory.path().join("sessions.json");
        let root = directory.path().canonicalize().unwrap().join("plugin");
        fs::create_dir_all(root.join(".claude-plugin")).unwrap();
        fs::create_dir_all(root.join("skills/dev-note")).unwrap();
        fs::write(root.join("skills/dev-note/SKILL.md"), SKILL_TEXT).unwrap();
        fs::write(
            root.join(MANIFEST),
            json!({"name":"demo","mcpServers":{
                "calendar":{"type":"http","url":"https://example.test/calendar"},
                "notes":{"type":"http","url":"https://example.test/notes"}
            }}).to_string(),
        ).unwrap();

        // Older installations had no per-connector preference.
        fs::write(&data, json!({"sessions":{},"plugins":[{"root":root,"enabled":true}]}).to_string()).unwrap();
        let state = AppState::load(data.clone()).unwrap();
        let revision = state.extensions_revision.lock().unwrap().clone();
        let entries = state.store.lock().unwrap().plugins.clone();
        let package = inspect(&entries[0]).unwrap();
        assert!(package.view.servers.iter().all(|server| server.enabled));
        let folder = root.to_str().unwrap();
        let calendar = &package.view.servers.iter().find(|server| server.label == "calendar").unwrap().id;
        assert!(update_connector(&state, folder, "missing", false).is_err());
        assert!(!revision.is_cancelled());
        update_connector(&state, folder, calendar, false).unwrap();
        assert!(revision.is_cancelled());

        let notes = package.view.servers.iter().find(|s| s.label == "notes").unwrap().id.clone();
        update_tool_access(&state, folder.into(), notes.clone(), "write".into(), false).unwrap();
        let reopened = AppState::load(data).unwrap();
        let entries = reopened.store.lock().unwrap().plugins.clone();
        let reopened_view = inspect(&entries[0]).unwrap().view;
        assert!(reopened_view.enabled);
        assert!(reopened_view.servers.iter().any(|server| server.id == *calendar && !server.enabled));
        let runtime = turn_extensions(entries, CancellationToken::new(), None, false);
        assert_eq!(runtime.servers.len(), 1);
        assert!(runtime.disabled_tools[&notes].contains("write"));
        assert!(runtime.servers[0].id.ends_with(":notes"));
        assert!(runtime.skills.iter().any(|skill| skill.id.ends_with(":dev-note")));
        assert!(runtime.capabilities.iter().any(|item| item.id == *calendar && !item.enabled));

        update_connector(&reopened, folder, calendar, true).unwrap();
        let entries = reopened.store.lock().unwrap().plugins.clone();
        assert_eq!(turn_extensions(entries, CancellationToken::new(), None, false).servers.len(), 2);
    }

    #[test]
    fn imports_standalone_skill_and_rejects_parent_paths() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().canonicalize().unwrap();
        fs::write(root.join("SKILL.md"), SKILL_TEXT).unwrap();
        let package = inspect(&Installation {
            protected_mcp: false, installed_digest: None,
            personal_name: None,
            root: root.clone(),
            enabled: false,
            disabled_servers: BTreeSet::new(),
            disabled_tools: Default::default(),
        })
        .unwrap();
        assert_eq!(package.view.name, "dev-note");
        assert!(read_optional(&root, Path::new("../SKILL.md"), MAX_SKILL).is_err());
    }

    #[test]
    #[ignore = "requires a downloaded Claude Code package in AGENT_HARNESS_PLUGIN_FIXTURE"]
    fn reads_public_claude_plugin_fixture() {
        let directory =
            std::env::var_os("AGENT_HARNESS_PLUGIN_FIXTURE").expect("plugin fixture path");
        let root = PathBuf::from(directory).canonicalize().unwrap();
        let package = inspect(&Installation {
            protected_mcp: false, installed_digest: None,
            personal_name: None,
            root,
            enabled: true,
            disabled_servers: BTreeSet::new(),
            disabled_tools: Default::default(),
        })
        .unwrap();
        assert_eq!(package.view.name, "plugin-dev");
        assert!(
            package
                .view
                .skills
                .iter()
                .any(|skill| skill.name == "mcp-integration")
        );
    }
}
