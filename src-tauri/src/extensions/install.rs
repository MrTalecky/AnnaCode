use super::*;
use tauri_plugin_dialog::DialogExt;

const MAX_ARCHIVE: u64 = 16 * 1024 * 1024;
const MAX_EXPANDED: u64 = 32 * 1024 * 1024;

#[tauri::command]
pub async fn install_package(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    mcp: bool,
) -> Result<Option<PluginView>, String> {
    let (send, receive) = tokio::sync::oneshot::channel();
    let dialog = app
        .dialog()
        .file()
        .set_title("MCP settings go to Keychain. Original files stay unchanged.");
    let dialog = if mcp {
        dialog.add_filter("MCP configuration", &["json"])
    } else {
        dialog.add_filter("Plugin or skill", &["zip", "skill", "md"])
    };
    dialog.pick_file(move |path| {
        let _ = send.send(path);
    });
    let Some(file) = receive.await.map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    let file = file.into_path().map_err(|e| e.to_string())?;
    let directory = state.path.with_file_name("installed-plugins");
    let (stage, entry) =
        tauri::async_runtime::spawn_blocking(move || prepare(&directory, &file, mcp))
            .await
            .map_err(|e| e.to_string())??;
    register(&state, stage, entry).map(Some)
}

pub(super) struct Stage {
    dir: Option<tempfile::TempDir>,
    secured: bool,
    root: PathBuf,
}
impl Drop for Stage {
    fn drop(&mut self) {
        if self.secured {
            let _ = forget(&self.root);
        }
    }
}

#[cfg(target_os = "macos")]
mod vault {
    use super::*;
    use security_framework::passwords;
    const SERVICE: &str = "com.mrtalecky.agentharness.installed-mcp";
    fn account(root: &Path) -> String {
        format!("{:x}", Sha256::digest(root.as_os_str().as_encoded_bytes()))
    }
    pub(crate) fn optional_servers(root: &Path) -> Result<Option<Value>, String> {
        let data = match passwords::get_generic_password(SERVICE, &account(root)) {
            Ok(data) => data,
            Err(e) if e.code() == -25300 => return Ok(None),
            Err(_) => {
                return Err(
                    "Cannot read MCP settings. Allow AnnaCode access to Keychain and retry.".into(),
                );
            }
        };
        serde_json::from_slice(&data)
            .map(Some)
            .map_err(|_| "Invalid MCP settings in Keychain.".into())
    }
    pub(crate) fn save_servers(root: &Path, data: &Value) -> Result<(), String> {
        passwords::set_generic_password(SERVICE, &account(root), data.to_string().as_bytes())
            .map_err(|_| {
                "Could not save MCP settings to Keychain. Check access and configuration size."
                    .into()
            })
    }
    pub(crate) fn forget(root: &Path) -> Result<(), String> {
        match passwords::delete_generic_password(SERVICE, &account(root)) {
            Ok(()) => Ok(()),
            Err(e) if e.code() == -25300 => Ok(()),
            Err(_) => Err("Allow Keychain access to remove MCP settings.".into()),
        }
    }
}
#[cfg(not(target_os = "macos"))]
mod vault {
    use super::*;
    const ERROR: &str = "Installing MCP settings requires macOS Keychain. Link a folder instead.";
    pub(crate) fn optional_servers(_: &Path) -> Result<Option<Value>, String> {
        Err(ERROR.into())
    }
    pub(crate) fn save_servers(_: &Path, _: &Value) -> Result<(), String> {
        Err(ERROR.into())
    }
    pub(crate) fn forget(_: &Path) -> Result<(), String> {
        Err(ERROR.into())
    }
}
pub(super) use vault::{forget, optional_servers, save_servers};
pub(super) fn read_servers(root: &Path) -> Result<Value, String> {
    optional_servers(root)?
        .ok_or_else(|| "Missing MCP settings in Keychain. Reinstall this package.".to_string())
}

fn protect_archive(stage: &mut Stage, disabled: &mut BTreeSet<String>) -> Result<(), String> {
    let root = &stage.root;
    let source = read_optional(root, Path::new(MANIFEST), MAX_FILE)?.ok_or("Missing manifest.")?;
    let mut manifest: Value =
        serde_json::from_str(&source).map_err(|_| "Invalid plugin manifest.")?;
    let location = manifest
        .as_object_mut()
        .ok_or("Invalid plugin manifest.")?
        .remove("mcpServers");
    let mut files = BTreeSet::new();
    let mut map = BTreeMap::new();
    let mut issues = Vec::new();
    if root.join(".mcp.json").exists() {
        files.insert(".mcp.json".to_string());
    }
    let mut items = vec![];
    if files.contains(".mcp.json") {
        items.push(Value::String(".mcp.json".into()));
    }
    match location {
        Some(Value::Array(a)) if a.len() > 8 => {
            return Err("Too many MCP configuration files.".into());
        }
        Some(Value::Array(a)) => items.extend(a),
        Some(Value::Null) | None => {}
        Some(v) => items.push(v),
    }
    if items.is_empty() {
        return Ok(());
    }
    for item in items {
        let config = if let Some(path) = item.as_str() {
            files.insert(path.to_string());
            read_mcp_file(root, path)?.ok_or("Missing MCP configuration.")?
        } else {
            item
        };
        merge_servers(config, &mut map, &mut issues);
    }
    if !issues.is_empty() || map.len() > 16 {
        return Err("Invalid MCP server map or more than 16 servers.".into());
    }
    for path in files {
        let file = resolve(root, Path::new(&path))?;
        if file == root.join(MANIFEST) {
            return Err("Invalid MCP configuration path.".into());
        }
        fs::remove_file(file).map_err(|_| "Cannot remove staged MCP file.")?;
    }
    fs::write(root.join(MANIFEST), manifest.to_string()).map_err(|e| e.to_string())?;
    for (name, value) in &map {
        if value.get("disabled") == Some(&Value::Bool(true))
            || value.get("enabled") == Some(&Value::Bool(false))
        {
            disabled.insert(name.clone());
        }
    }
    save_servers(root, &Value::Object(map.into_iter().collect()))?;
    stage.secured = true;
    Ok(())
}

pub(super) async fn service(
    state: &AppState,
    id: &str,
    name: &str,
    config: Value,
    cancel: CancellationToken,
) -> Result<PluginView, String> {
    let directory = state.path.with_file_name("installed-plugins");
    fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    let dir = tempfile::Builder::new()
        .prefix("package-")
        .tempdir_in(directory)
        .map_err(|e| e.to_string())?;
    let root = dir.path().canonicalize().map_err(|e| e.to_string())?;
    let mut stage = Stage {
        dir: Some(dir),
        root: root.clone(),
        secured: false,
    };
    fs::create_dir(root.join(".claude-plugin")).map_err(|e| e.to_string())?;
    fs::write(
        root.join(MANIFEST),
        serde_json::json!({"name":id,"displayName":name}).to_string(),
    )
    .map_err(|e| e.to_string())?;
    if directory::public_config(id).as_ref() != Some(&config) {
        save_servers(&root, &serde_json::json!({(id):config}))?;
        stage.secured = true;
    }
    let entry = Installation {
        root,
        installed_digest: Some(format!("service:{id}")),
        protected_mcp: stage.secured,
        personal_name: None,
        enabled: true,
        disabled_servers: Default::default(),
        disabled_tools: Default::default(),
    };
    let package = inspect(&entry)?;
    let server = package
        .servers
        .first()
        .ok_or("Invalid service configuration.")?;
    let tools = server
        .inspect_tools(cancel.clone())
        .await
        .map_err(|reason| {
            let message = reason.to_ascii_lowercase();
            if message.contains("authoriz") || message.contains("401") || message.contains("403") {
                "The server denied access. Check account permissions and try again."
            } else if message.contains("timed out") {
                "The server took too long to respond. Try again."
            } else if id == "figma" {
                "Open Figma Desktop and enable the MCP server in Dev Mode."
            } else {
                "Could not list tools. Check the server address and connection, then retry."
            }
        })?;
    if tools.is_empty() {
        return Err("No tools available. Check your account permissions.".into());
    }
    if cancel.is_cancelled() {
        return Err("Connection cancelled.".into());
    }
    let mut view = register(state, stage, entry)?;
    view.inspected_tools = Some(tools);
    Ok(view)
}

pub(super) fn register(state: &AppState, mut stage: Stage, entry: Installation) -> Result<PluginView, String> {
    let view = inspect(&entry)?.view;
    if view.skills.is_empty() && view.servers.is_empty() && view.agents.is_empty() {
        return Err(view
            .issues
            .first()
            .cloned()
            .unwrap_or_else(|| "No supported skills, agents or MCP servers found.".into()));
    }
    let mut store = state.store.lock().expect("session state");
    if let Some(existing) = store
        .plugins
        .iter()
        .find(|item| item.installed_digest == entry.installed_digest)
    {
        return Ok(inspect(existing)?.view);
    }
    if store.plugins.len() >= MAX_PACKAGES {
        return Err("Remove a package before installing another.".into());
    }
    store.plugins.push(entry);
    if let Err(error) = state.save(&store) {
        store.plugins.pop();
        return Err(error);
    }
    stage.secured = false;
    let _ = stage.dir.take().unwrap().keep();
    Ok(view)
}

pub(super) fn prepare(directory: &Path, file: &Path, mcp: bool) -> Result<(Stage, Installation), String> {
    let run = || -> Result<_, std::io::Error> {
        if !file.is_file() {
            return Err(std::io::Error::other("Select a regular file."));
        }
        let mut bytes = Vec::new();
        File::open(file)?
            .take(MAX_ARCHIVE + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_ARCHIVE {
            return Err(std::io::Error::other("Choose a file under 16 MB."));
        }
        fs::create_dir_all(directory)?;
        let stage = tempfile::Builder::new()
            .prefix("package-")
            .tempdir_in(directory)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(stage.path(), fs::Permissions::from_mode(0o700))?;
        }
        Ok((stage, bytes))
    };
    let (stage, bytes) = run().map_err(|e| e.to_string())?;
    let root = stage.path().canonicalize().map_err(|e| e.to_string())?;
    let mut stage = Stage {
        dir: Some(stage),
        secured: false,
        root: root.clone(),
    };
    let extension = file
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mut disabled = BTreeSet::new();
    match (mcp, extension.as_str()) {
        (false, "zip" | "skill") => unpack(&bytes, &root)?,
        (false, "md") => fs::write(root.join("SKILL.md"), &bytes).map_err(|e| e.to_string())?,
        (true, "json") => {
            if bytes.len() as u64 > MAX_FILE {
                return Err("MCP configuration exceeds 256 KB.".into());
            }
            let config: Value = serde_json::from_slice(&bytes).map_err(|_| "Invalid MCP JSON.")?;
            let servers = config
                .get("mcpServers")
                .unwrap_or(&config)
                .as_object()
                .filter(|s| !s.is_empty() && s.len() <= 16)
                .ok_or("Expected a map of 1–16 MCP servers.")?;
            let title = servers.keys().cloned().collect::<Vec<_>>().join(", ");
            for (name, value) in servers {
                if value.get("disabled") == Some(&Value::Bool(true))
                    || value.get("enabled") == Some(&Value::Bool(false))
                {
                    disabled.insert(name.clone());
                }
            }
            let name = format!("mcp-{}", &format!("{:x}", Sha256::digest(&bytes))[..12]);
            let manifest = serde_json::json!({"name":name,"displayName":title});
            fs::create_dir(root.join(".claude-plugin")).map_err(|e| e.to_string())?;
            fs::write(root.join(MANIFEST), manifest.to_string()).map_err(|e| e.to_string())?;
            save_servers(&root, &Value::Object(servers.clone()))?;
            stage.secured = true;
        }
        _ => return Err("Choose a supported file type.".into()),
    }
    if !mcp && root.join(MANIFEST).is_file() {
        protect_archive(&mut stage, &mut disabled)?;
    }
    let mut entry = Installation {
        protected_mcp: stage.secured,
        root,
        installed_digest: Some(format!("{:x}", Sha256::digest(&bytes))),
        personal_name: None,
        enabled: false,
        disabled_servers: Default::default(),
        disabled_tools: Default::default(),
    };
    if stage.secured {
        let view = inspect(&entry)?.view;
        for server in &view.servers {
            if disabled.contains(&server.label) {
                entry.disabled_servers.insert(server.id.clone());
            }
        }
        if mcp && let Some(issue) = view.issues.first() {
            return Err(issue.clone());
        }
    }
    Ok((stage, entry))
}

fn unpack(bytes: &[u8], root: &Path) -> Result<(), String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|_| "Choose a valid ZIP or .skill archive.")?;
    if zip.len() > 1024 {
        return Err("Archive exceeds 1,024 entries.".into());
    }
    let mut remaining = MAX_EXPANDED;
    for index in 0..zip.len() {
        let mut item = zip
            .by_index(index)
            .map_err(|_| "Cannot read archive entry.")?;
        let name = item.name().map_err(|_| "Invalid archive filename.")?;
        let path = Path::new(name.as_ref());
        if !relative_component(path)
            || name.contains('\\')
            || item.is_symlink()
            || path.components().count() > 32
        {
            return Err("Archive contains a link or invalid path.".into());
        }
        if item.is_dir() || path.starts_with("__MACOSX") || path.ends_with(".DS_Store") {
            continue;
        }
        let target = root.join(path);
        fs::create_dir_all(target.parent().unwrap()).map_err(|e| e.to_string())?;
        let mut out =
            File::create_new(target).map_err(|_| "Duplicate or invalid archive entry.")?;
        let size = std::io::copy(&mut (&mut item).take(remaining + 1), &mut out)
            .map_err(|_| "Cannot extract archive entry.")?;
        remaining = remaining
            .checked_sub(size)
            .ok_or("Expanded package exceeds 32 MB.")?;
    }
    let entries = fs::read_dir(root)
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    if entries.len() == 1 && entries[0].path().is_dir() && !root.join(MANIFEST).exists() {
        let nested = entries[0].path();
        for child in fs::read_dir(&nested).map_err(|e| e.to_string())? {
            let child = child.map_err(|e| e.to_string())?;
            fs::rename(child.path(), root.join(child.file_name())).map_err(|e| e.to_string())?;
        }
        fs::remove_dir(nested).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub(super) fn remove_copy(state: &AppState, root: &Path) -> Result<(), String> {
    if !root.exists() {
        return Ok(());
    }
    let parent = state
        .path
        .with_file_name("installed-plugins")
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if root.parent() != Some(parent.as_path())
        || !root
            .file_name()
            .is_some_and(|s| s.to_string_lossy().starts_with("package-"))
    {
        return Err("Unexpected installation path.".into());
    }
    fs::remove_dir_all(root).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    fn archive(files: &[(&str, &str)]) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for &(name, text) in files {
            writer
                .start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(text.as_bytes()).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn installed_package_is_durable_opt_in_and_removable() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("sessions.json");
        let directory = temp.path().join("installed-plugins");
        let state = AppState::load(path.clone()).unwrap();
        let file = temp.path().join("package.zip");
        fs::write(&file,archive(&[
            ("sample/.claude-plugin/plugin.json",r#"{"name":"sample"}"#),
            ("sample/skills/notes/SKILL.md","---\nname: notes\ndescription: Review notes.\n---\nSummarize notes."),
            ("sample/.mcp.json",r#"{"mcpServers":{"gitlab":{"command":"fixture"},"github":{"url":"https://example.test/mcp"}}}"#)
        ])).unwrap();
        for _ in 0..2 {
            let (stage, entry) = prepare(&directory, &file, false).unwrap();
            let view = register(&state, stage, entry).unwrap();
            assert!(!view.enabled);
            assert_eq!((view.skills.len(), view.servers.len()), (1, 2));
        }
        assert_eq!(fs::read_dir(&directory).unwrap().count(), 1);
        fs::remove_file(file).unwrap();
        let state = AppState::load(path).unwrap();
        let catalog = || {
            turn_extensions(
                state.store.lock().unwrap().plugins.clone(),
                CancellationToken::new(),
                None,
                false,
            )
        };
        assert!(catalog().servers.is_empty());
        let folder = state.store.lock().unwrap().plugins[0]
            .root
            .display()
            .to_string();
        set_enabled(&state, folder.clone(), true).unwrap();
        let active = catalog();
        assert_eq!(active.servers.len(), 2);
        assert!(active.skills.iter().any(|s| s.id.ends_with(":notes")));
        update_connector(&state, &folder, &active.servers[0].id, false).unwrap();
        assert_eq!(catalog().servers.len(), 1);
        set_enabled(&state, folder.clone(), false).unwrap();
        assert!(catalog().servers.is_empty());
        remove_registered(&state, folder.clone()).unwrap();
        assert!(!Path::new(&folder).exists());
    }

    #[tokio::test]
    async fn mcp_file_uses_active_connector_and_remembers_tool_permissions() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("sessions.json");
        let state = AppState::load(path.clone()).unwrap();
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../crates/harness-core/tests/fixtures/issue_tracker.py");
        let file = tmp.path().join(".mcp.json");
        fs::write(
            &file,
            serde_json::json!({"mcpServers":{
                "youtrack":{"command":"python3","args":[fixture]},
                "unused":{"disabled":true,"url":"https://example.test/mcp"}
            }})
            .to_string(),
        )
        .unwrap();
        let (stage, entry) = prepare(&tmp.path().join("installed-plugins"), &file, true).unwrap();
        let view = register(&state, stage, entry).unwrap();
        assert!(!view.enabled);
        set_enabled(&state, view.folder.clone(), true).unwrap();
        let active = turn_extensions(
            state.store.lock().unwrap().plugins.clone(),
            CancellationToken::new(),
            None,
            false,
        );
        assert_eq!(active.servers.len(), 1);
        let server = &active.servers[0];
        let tools = server
            .inspect_tools(CancellationToken::new())
            .await
            .unwrap();
        assert!(tools.iter().any(|t| t["name"] == "get_issue"));
        update_tool_access(
            &state,
            view.folder.clone(),
            server.id.clone(),
            "get_issue".into(),
            false,
        )
        .unwrap();
        let reopened = AppState::load(path).unwrap();
        let active = turn_extensions(
            reopened.store.lock().unwrap().plugins.clone(),
            CancellationToken::new(),
            None,
            false,
        );
        assert!(active.disabled_tools[&server.id].contains("get_issue"));
        remove_registered(&reopened, view.folder).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    #[ignore = "public read-only MCP tools/list over HTTPS"]
    async fn public_mcp_list() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join(".mcp.json");
        fs::write(
            &file,
            r#"{"docs":{"url":"https://docs.mcp.cloudflare.com/mcp"}}"#,
        )
        .unwrap();
        let (_stage, entry) = prepare(tmp.path(), &file, true).unwrap();
        let package = inspect(&entry).unwrap();
        for _ in 0..2 {
            let tools = package.servers[0]
                .inspect_tools(CancellationToken::new())
                .await
                .unwrap();
            assert!(!tools.is_empty());
            println!("Remote tools: {}", tools.len());
        }
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn http_import_keychain_and_revocation() {
        use std::io::{BufRead, BufReader};
        use std::process::{Command, Stdio};
        let mut fixture=Command::new("python3").args(["-u","-c",r#"
import json,http.server
class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self,*args): pass
    def do_GET(self): self.send_error(405)
    def do_POST(self):
        msg=json.loads(self.rfile.read(int(self.headers['Content-Length'])))
        if self.headers.get('Authorization')!='Bearer demo-test-only' or not self.server.ready:
            self.server.ready=True
            self.send_error(401)
            return
        if 'id' not in msg:
            self.send_response(202)
            self.end_headers()
            return
        result={'protocolVersion':msg['params']['protocolVersion'],'capabilities':{'tools':{}},'serverInfo':{'name':'qa','version':'1'}} if msg['method']=='initialize' else {'tools':[{'name':'notes','inputSchema':{'type':'object'}}]}
        self.send_response(200)
        self.send_header('Content-Type','application/json')
        self.end_headers()
        self.wfile.write(json.dumps({'jsonrpc':'2.0','id':msg['id'],'result':result}).encode())
server=http.server.HTTPServer(('127.0.0.1',0),Handler)
server.ready=False
print(server.server_port)
server.serve_forever()
"#]).stdout(Stdio::piped()).spawn().unwrap();
        struct Cleanup(std::process::Child);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let port = BufReader::new(fixture.stdout.take().unwrap())
            .lines()
            .next()
            .unwrap()
            .unwrap();
        let _cleanup = Cleanup(fixture);
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("sessions.json");
        let state = AppState::load(path.clone()).unwrap();
        let file = tmp.path().join(".mcp.json");
        fs::write(&file,serde_json::json!({"docs":{"url":format!("http://127.0.0.1:{port}/mcp"),"headers":{"Authorization":"Bearer demo-test-only"}}}).to_string()).unwrap();
        let (stage, entry) = prepare(&tmp.path().join("installed-plugins"), &file, true).unwrap();
        let root = entry.root.clone();
        let view = register(&state, stage, entry).unwrap();
        assert!(!root.join(".mcp.json").exists());
        for f in [&path, &root.join(MANIFEST)] {
            assert!(!fs::read_to_string(f).unwrap().contains("demo-test-only"));
        }
        set_enabled(&state, view.folder.clone(), true).unwrap();
        let state = AppState::load(path).unwrap();
        let active = || {
            turn_extensions(
                state.store.lock().unwrap().plugins.clone(),
                CancellationToken::new(),
                None,
                false,
            )
        };
        let server = &active().servers[0];
        let error = server
            .inspect_tools(CancellationToken::new())
            .await
            .unwrap_err();
        assert!(!error.contains("demo-test-only"));
        for _ in 0..2 {
            assert_eq!(
                server
                    .inspect_tools(CancellationToken::new())
                    .await
                    .unwrap()[0]["name"],
                "notes"
            );
        }
        update_tool_access(
            &state,
            view.folder.clone(),
            server.id.clone(),
            "notes".into(),
            false,
        )
        .unwrap();
        assert!(active().disabled_tools[&server.id].contains("notes"));
        update_connector(&state, &view.folder, &server.id, false).unwrap();
        assert!(active().servers.is_empty());
        remove_registered(&state, view.folder).unwrap();
        assert!(read_servers(&root).is_err());
    }

    #[test]
    fn standalone_files_and_invalid_imports() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("copies");
        for (name, body, mcp, valid) in [
            (
                "SKILL.md",
                "---\nname: notes\ndescription: Notes.\n---\nSummarize.",
                false,
                true,
            ),
            (
                "servers.json",
                r#"{"mcpServers":{"github":{"url":"https://example.test/mcp"}}}"#,
                true,
                true,
            ),
            (
                "bad.json",
                r#"{"mcpServers":{"bad":{"type":"other"}}}"#,
                true,
                false,
            ),
        ] {
            let file = tmp.path().join(name);
            fs::write(&file, body).unwrap();
            let result = prepare(&dir, &file, mcp);
            assert_eq!(result.is_ok(), valid);
            if let Ok((_stage, entry)) = result {
                assert!(inspect(&entry).is_ok());
            }
        }
        let dir = tempfile::tempdir().unwrap();
        assert!(unpack(&archive(&[("../outside", "x")]), dir.path()).is_err());
    }
}
