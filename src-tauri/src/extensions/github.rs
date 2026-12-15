// Public GitHub data only. Never clone a repository, run its build or use git credentials.
use super::*;
use reqwest::{Client, Url};
use serde_json::json;
use std::{io::Write, time::Duration};

fn client() -> Result<Client, String> {
    Client::builder()
        .user_agent("AnnaCode")
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())
}

async fn read(request: reqwest::RequestBuilder, limit: usize) -> Result<Vec<u8>, String> {
    let mut res = request
        .send()
        .await
        .map_err(|_| "Could not reach the registry. Check your connection.")?;
    match res.status().as_u16() {
        200 => (),
        403 | 429 => return Err("Public API access limited. Retry later.".into()),
        404 => return Err("Public repository, revision or package not found.".into()),
        code => return Err(format!("Registry request failed ({code}).")),
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|_| "Download interrupted.")? {
        if bytes.len() + chunk.len() > limit {
            return Err("Download exceeds the size limit.".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

fn repository(repo: &str) -> bool {
    repo.split_once('/').is_some_and(|(owner, name)| {
        [owner, name]
            .into_iter()
            .all(|s| valid_name(s) && s != "." && s != "..")
    })
}

#[tauri::command]
pub async fn github_search(query: String) -> Result<Vec<Value>, String> {
    if query.trim().is_empty()
        || query.len() > 100
        || !query
            .chars()
            .all(|c| c.is_alphanumeric() || " ._-".contains(c))
    {
        return Err("Enter a short search term or owner/repository.".into());
    }
    let req = client()?
        .get("https://api.github.com/search/repositories")
        .query(&[
            ("q", format!("{query} archived:false fork:false").as_str()),
            ("sort", "stars"),
            ("per_page", "10"),
        ]);
    let result: Value = serde_json::from_slice(&read(req, 512 * 1024).await?)
        .map_err(|_| "Invalid search response.")?;
    Ok(result["items"].as_array().ok_or("Missing search results.")?.iter().filter_map(|item|{
        let repo=item["full_name"].as_str()?;
        repository(repo).then(||json!({"repo":repo,"stars":item["stargazers_count"],"description":item["description"]}))
    }).collect())
}

#[derive(Deserialize)]
struct Node {
    path: String,
    mode: String,
    size: Option<usize>,
}
#[derive(Deserialize)]
struct Tree {
    tree: Vec<Node>,
    truncated: bool,
}

fn safe_path(path: &str) -> bool {
    path.len() <= 500
        && !path.contains(['\\', ':'])
        && !path
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        && path
            .split('/')
            .all(|s| !matches!(s, "" | "." | "..") && !s.eq_ignore_ascii_case(".git"))
}
fn kind(path: &str) -> Option<&'static str> {
    if path == MANIFEST || path.ends_with(&format!("/{MANIFEST}")) {
        return Some("plugin");
    }
    match path.rsplit('/').next()? {
        "SKILL.md" => Some("skill"),
        ".mcp.json" | "mcp.json" => Some("config"),
        "server.json" => Some("server"),
        _ => None,
    }
}
fn pinned(sha: &str) -> bool {
    sha.len() == 40 && sha.bytes().all(|b| b.is_ascii_hexdigit())
}

async fn tree(client: &Client, repo: &str, sha: &str) -> Result<Vec<Node>, String> {
    if !repository(repo) || !pinned(sha) {
        return Err("Invalid repository or commit.".into());
    }
    let request = client.get(format!(
        "https://api.github.com/repos/{repo}/git/trees/{sha}?recursive=1"
    ));
    let tree: Tree = serde_json::from_slice(&read(request, 8 * 1024 * 1024).await?)
        .map_err(|_| "Invalid repository tree.")?;
    if tree.truncated {
        return Err("Repository too large. Import a local archive instead.".into());
    }
    Ok(tree.tree)
}

#[tauri::command]
pub async fn github_catalog(repo: String, revision: String) -> Result<Value, String> {
    if !repository(&repo) || !valid_name(&revision) || matches!(revision.as_str(), "." | "..") {
        return Err("Invalid repository or revision.".into());
    }
    let client = client()?;
    let req = client
        .get(format!(
            "https://api.github.com/repos/{repo}/commits/{revision}"
        ))
        .header("Accept", "application/vnd.github.sha");
    let sha = String::from_utf8(read(req, 128).await?).map_err(|_| "Invalid commit.")?;
    let sha = sha.trim();
    let files = tree(&client, &repo, sha).await?;
    let paths: Vec<_> = files
        .iter()
        .filter(|n| {
            matches!(n.mode.as_str(), "100644" | "100755")
                && safe_path(&n.path)
                && kind(&n.path).is_some()
        })
        .map(|n| &n.path)
        .collect();
    Ok(json!({"sha":sha,"paths":paths}))
}

#[derive(Deserialize)]
pub struct Source {
    repo: String,
    sha: String,
    path: String,
}
impl Source {
    async fn download(&self, client: &Client, path: &str, limit: usize) -> Result<Vec<u8>, String> {
        if !repository(&self.repo) || !pinned(&self.sha) || !safe_path(path) {
            return Err("Invalid GitHub source.".into());
        }
        let mut url = Url::parse("https://raw.githubusercontent.com").unwrap();
        url.path_segments_mut()
            .unwrap()
            .extend(self.repo.split('/'))
            .push(&self.sha)
            .extend(path.split('/'));
        read(client.get(url), limit).await
    }
}

fn endpoint(address: &str) -> Result<Url, String> {
    let url = Url::parse(address).map_err(|_| "Invalid MCP address.")?;
    if url.scheme() != "https"
        || !url
            .domain()
            .is_some_and(|h| h.contains('.') && !h.ends_with(".local"))
        || url.port().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || address.contains(['{', '}'])
    {
        return Err("Expected a public HTTPS endpoint.".into());
    }
    Ok(url)
}

// Only a single plain URL may connect immediately. Keep arbitrary config disabled.
fn simple_remote(map: &serde_json::Map<String, Value>) -> Option<String> {
    if map.len() != 1 {
        return None;
    }
    let item = map.values().next()?.as_object()?;
    if !item.keys().all(|k| matches!(k.as_str(), "type" | "url"))
        || !matches!(
            item.get("type").map(Value::as_str),
            None | Some(Some("http" | "streamable-http"))
        )
    {
        return None;
    }
    endpoint(item.get("url")?.as_str()?)
        .ok()
        .map(|u| u.to_string())
}

// A server manifest describes a distribution, not arbitrary install commands.
// Only accept self-contained transports. Anything requiring inputs needs manual configuration.
async fn distribution(
    client: &Client,
    src: &Source,
    manifest: &Value,
) -> Result<(String, Value), String> {
    let name = manifest["name"]
        .as_str()
        .and_then(|s| s.rsplit('/').next())
        .filter(|s| valid_name(s))
        .ok_or("Missing MCP server name.")?;
    let repo = format!("https://github.com/{}", src.repo);
    if !manifest["repository"]["url"]
        .as_str()
        .is_some_and(|s| s.trim_end_matches(".git").eq_ignore_ascii_case(&repo))
    {
        return Err("MCP repository does not match the selected source.".into());
    }
    if let Some(remote) = manifest["remotes"].as_array().and_then(|a| {
        a.iter()
            .find(|r| r["type"] == "streamable-http" && optional(&r["headers"]))
    }) {
        let address = remote["url"].as_str().ok_or("Missing MCP address.")?;
        let url = endpoint(address)?;
        return Ok((
            url.to_string(),
            json!({name:{"type":"http","url":url.to_string()}}),
        ));
    }
    let package = manifest["packages"]
        .as_array()
        .and_then(|p| {
            p.iter().find(|p| {
                p["registryType"] == "npm"
                    && p["transport"]["type"] == "stdio"
                    && [
                        "runtimeArguments",
                        "packageArguments",
                        "environmentVariables",
                    ]
                    .iter()
                    .all(|k| empty(&p[*k]))
            })
        })
        .ok_or("This server needs manual setup. Import its MCP configuration in Plugins.")?;
    let id = package["identifier"]
        .as_str()
        .ok_or("Missing npm package name.")?;
    if !id.strip_prefix('@').is_some_and(|s| {
        repository(s)
            && s.split('/')
                .all(|part| part.as_bytes()[0].is_ascii_alphanumeric())
    }) {
        return Err("Expected a scoped npm package.".into());
    }
    let version = package["version"].as_str().unwrap_or("latest");
    if !valid_name(version) || version.starts_with('.') {
        return Err("Invalid npm version.".into());
    }
    let req = client.get(format!(
        "https://registry.npmjs.org/{}/{version}",
        id.replace('/', "%2f")
    ));
    let info: Value = serde_json::from_slice(&read(req, 512 * 1024).await?)
        .map_err(|_| "Invalid npm metadata.")?;
    let pinned_version = info["version"]
        .as_str()
        .filter(|s| valid_name(s) && s.as_bytes()[0].is_ascii_digit())
        .ok_or("Invalid npm release.")?;
    if info["name"] != id
        || info["mcpName"] != manifest["name"]
        || !info["repository"]["url"].as_str().is_some_and(|s| {
            s.trim_start_matches("git+")
                .trim_end_matches(".git")
                .eq_ignore_ascii_case(&repo)
        })
    {
        return Err("The npm package and GitHub MCP metadata do not match.".into());
    }
    let spec = format!("{id}@{pinned_version}");
    let args = [
        "--yes",
        "--ignore-scripts",
        "--registry=https://registry.npmjs.org",
        spec.as_str(),
    ];
    Ok((
        format!("npx {}", args.join(" ")),
        json!({name:{"command":"npx","args":args}}),
    ))
}
fn optional(v: &Value) -> bool {
    v.is_null()
        || v.as_array()
            .is_some_and(|items| items.iter().all(|i| i["isRequired"] == false))
}
fn empty(v: &Value) -> bool {
    v.is_null() || v.as_array().is_some_and(Vec::is_empty)
}

struct Plan {
    review: Value,
    files: Vec<(String, String, usize)>,
    config: Option<Vec<u8>>,
}

fn selected_files(path: &str, nodes: Vec<Node>) -> Result<Vec<(String, String, usize)>, String> {
    let prefix = path
        .strip_suffix(if kind(path) == Some("plugin") {
            MANIFEST
        } else {
            "SKILL.md"
        })
        .ok_or("Invalid package path.")?;
    let mut files = Vec::new();
    let mut budget = 15 * 1024 * 1024usize;
    for n in nodes {
        if !n.path.starts_with(prefix) || n.mode == "040000" {
            continue;
        }
        if !matches!(n.mode.as_str(), "100644" | "100755") || !safe_path(&n.path) {
            return Err("Package contains links, submodules or unsupported paths.".into());
        }
        let local = n.path[prefix.len()..].to_owned();
        if kind(path) == Some("skill")
            && (local.eq_ignore_ascii_case(MANIFEST) || local.eq_ignore_ascii_case(".mcp.json"))
        {
            return Err("Select the plugin manifest instead of its root skill.".into());
        }
        let size = n.size.ok_or("Missing file size.")?;
        budget = budget.checked_sub(size).ok_or("Package exceeds 15 MB.")?;
        files.push((n.path, local, size));
        if files.len() > 100 {
            return Err("More than 100 files. Select a smaller package.".into());
        }
    }
    if !files.iter().any(|f| f.0 == path) {
        return Err("Manifest not found in this commit.".into());
    }
    Ok(files)
}

async fn plan(client: &Client, src: &Source) -> Result<Plan, String> {
    let mut kind = kind(&src.path).ok_or("Unsupported manifest.")?;
    let data = src.download(client, &src.path, MAX_FILE as usize).await?;
    let mut files = Vec::new();
    let mut config = None;
    let mut target = None;
    let title = if kind == "skill" || kind == "plugin" {
        files = selected_files(&src.path, tree(client, &src.repo, &src.sha).await?)?;
        if kind == "skill" {
            if data.len() > MAX_SKILL as usize {
                return Err("Skill exceeds 48 KB.".into());
            }
            parse_skill(std::str::from_utf8(&data).map_err(|_| "Invalid SKILL.md.")?)?
                .0
                .name
        } else {
            serde_json::from_slice::<Manifest>(&data)
                .map_err(|_| "Invalid plugin manifest.")?
                .name
        }
    } else {
        let doc: Value = serde_json::from_slice(&data).map_err(|_| "Invalid MCP manifest.")?;
        if kind == "server" {
            let (address, settings) = distribution(client, src, &doc).await?;
            target = Some(address);
            config = Some(settings.to_string().into_bytes());
            doc["name"].as_str().unwrap().to_string()
        } else {
            let map = doc
                .get("mcpServers")
                .unwrap_or(&doc)
                .as_object()
                .filter(|m| !m.is_empty() && m.len() <= 16 && m.keys().all(|s| valid_name(s)))
                .ok_or("Invalid MCP server map.")?;
            if let Some(url) = simple_remote(map) {
                target = Some(url);
                kind = "server";
            }
            config = Some(data);
            map.keys().cloned().collect::<Vec<_>>().join(", ")
        }
    };
    let hash = format!(
        "{:x}",
        Sha256::digest(json!([src.repo, src.sha, src.path, target]).to_string())
    );
    Ok(Plan {
        review: json!({"title":title,"kind":kind,"files":files.len(),"target":target,"hash":hash}),
        files,
        config,
    })
}

#[tauri::command]
pub async fn github_review(source: Source) -> Result<Value, String> {
    Ok(plan(&client()?, &source).await?.review)
}

async fn archive(
    client: &Client,
    src: &Source,
    files: Vec<(String, String, usize)>,
) -> Result<Vec<u8>, String> {
    use futures_util::{StreamExt, TryStreamExt, stream};
    let mut items = stream::iter(files)
        .map(|(path, local, size)| async move {
            let bytes = src.download(client, &path, size).await?;
            if bytes.len() != size {
                return Err("Unexpected file size.".to_string());
            }
            Ok((local, bytes))
        })
        .buffered(5);
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    while let Some((name, data)) = items.try_next().await? {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .map_err(|e| e.to_string())?;
        zip.write_all(&data).map_err(|e| e.to_string())?;
    }
    Ok(zip.finish().map_err(|e| e.to_string())?.into_inner())
}

async fn install_source(state: &AppState, src: Source, hash: String) -> Result<PluginView, String> {
    let client = client()?;
    let plan = plan(&client, &src).await?;
    if plan.review["hash"] != hash {
        return Err("Package changed. Review the source again.".into());
    }
    let builtin = plan.review["target"]
        .as_str()
        .and_then(directory::public_service);
    let digest = match builtin {
        Some((id, _)) => format!("service:{id}"),
        None => format!("github:{hash}"),
    };
    {
        let store = state.store.lock().expect("session state");
        if let Some(entry) = store
            .plugins
            .iter()
            .find(|p| p.installed_digest.as_ref() == Some(&digest))
        {
            return Ok(inspect(entry)?.view);
        }
    }
    if let Some((id, name)) = builtin {
        return install::service(
            state,
            id,
            name,
            json!({"url":plan.review["target"]}),
            CancellationToken::new(),
        )
        .await;
    }
    let mcp = plan.config.is_some();
    let bytes = match plan.config {
        Some(bytes) => bytes,
        None => archive(&client, &src, plan.files).await?,
    };
    let directory = state.path.with_file_name("installed-plugins");
    let (stage, mut entry) = tauri::async_runtime::spawn_blocking(move || {
        let mut file = tempfile::Builder::new()
            .suffix(if mcp { ".json" } else { ".zip" })
            .tempfile()
            .map_err(|e| e.to_string())?;
        file.write_all(&bytes).map_err(|e| e.to_string())?;
        install::prepare(&directory, file.path(), mcp)
    })
    .await
    .map_err(|e| e.to_string())??;
    entry.installed_digest = Some(digest);
    let mut inspected = None;
    if plan.review["kind"] == "skill" {
        if entry.protected_mcp || entry.root.join(MANIFEST).exists() {
            return Err("Unexpected plugin in skill.".into());
        }
        entry.enabled = true;
    } else if plan.review["kind"] == "server" {
        entry.enabled = true;
        let package = inspect(&entry)?;
        let server = package
            .servers
            .first()
            .ok_or("Invalid MCP configuration.")?;
        let tools = server
            .inspect_tools(CancellationToken::new())
            .await
            .map_err(
                |_| "Could not list MCP tools. Check server access or Node.js for local packages.",
            )?;
        if tools.is_empty() {
            return Err("MCP server returned no tools.".into());
        }
        inspected = Some(tools);
    }
    let mut view = install::register(state, stage, entry)?;
    view.inspected_tools = inspected;
    Ok(view)
}

#[tauri::command]
pub async fn github_install(
    state: State<'_, AppState>,
    source: Source,
    hash: String,
) -> Result<PluginView, String> {
    tokio::time::timeout(
        Duration::from_secs(120),
        install_source(&state, source, hash),
    )
    .await
    .map_err(|_| "Installation timed out.")?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_source_and_subtree() {
        assert!(repository("anthropics/skills"));
        for bad in ["..//", "../skills", "a/b/c", "a/b#", "a/foo?"] {
            assert!(!repository(bad))
        }
        for path in [
            "../SKILL.md",
            "a/../b",
            "a\\b",
            "a/.git/hooks",
            "a//b",
            "/root",
        ] {
            assert!(!safe_path(path))
        }
        let node = |path: &str, mode: &str| Node {
            path: path.to_string(),
            mode: mode.into(),
            size: Some(2),
        };
        let pick = |n| selected_files("a/SKILL.md", vec![node("a/SKILL.md", "100644"), n]);
        assert_eq!(pick(node("b/file", "100644")).unwrap().len(), 1);
        assert!(pick(node("a/link", "120000")).is_err());
        assert!(pick(node("a/.claude-plugin/plugin.json", "100644")).is_err());
        assert!(pick(node("a/../b", "100644")).is_err());
        assert!(pick(node("a/.mcp.json", "100644")).is_err());
    }
    #[tokio::test]
    async fn rejects_implicit_permissions() {
        let src = Source {
            repo: "a/b".into(),
            path: "server.json".into(),
            sha: "a".repeat(40),
        };
        let mut doc = json!({"name":"a/b","repository":{"url":"https://github.com/a/b"},"packages":[{"registryType":"npm","identifier":"@a/b","transport":{"type":"stdio"},"packageArguments":[{"isRequired":true}]}]});
        let c = client().unwrap();
        assert!(distribution(&c, &src, &doc).await.is_err());
        doc["remotes"] = json!([{"type":"streamable-http","url":"https://example.com/mcp"}]);
        let (address, config) = distribution(&c, &src, &doc).await.unwrap();
        assert_eq!(address, "https://example.com/mcp");
        assert_eq!(config["b"]["url"], address);
        doc["repository"]["url"] = json!("https://github.com/impostor/b");
        assert!(distribution(&c, &src, &doc).await.is_err());
    }
    #[test]
    fn auto_connect_requires_a_single_plain_https_url() {
        for item in [
            json!({"url":"http://localhost:3000"}),
            json!({"command":"run"}),
            json!({"url":"https://example.org/","env":{}}),
            json!({"url":"https://example.org/","disabled":true}),
        ] {
            assert!(simple_remote(json!({"sample":item}).as_object().unwrap()).is_none());
        }
        let config = json!({"sample":{"url":"https://example.org/mcp"}});
        assert_eq!(
            simple_remote(config.as_object().unwrap()).as_deref(),
            Some("https://example.org/mcp")
        );
    }

    #[tokio::test]
    #[ignore = "Public GitHub and hosted Context7 tools/list in an isolated profile"]
    async fn github_live_context7() {
        let tmp = tempfile::tempdir().unwrap();
        let state = AppState::load(tmp.path().join("sessions.json")).unwrap();
        let repo = "upstash/context7";
        let data = github_catalog(repo.into(), "HEAD".into()).await.unwrap();
        let source = || Source {
            repo: repo.into(),
            path: "server.json".into(),
            sha: data["sha"].as_str().unwrap().into(),
        };
        let review = github_review(source()).await.unwrap();
        assert_eq!(review["target"], "https://mcp.context7.com/mcp");
        let view = install_source(&state, source(), review["hash"].as_str().unwrap().into())
            .await
            .unwrap();
        let tools = view.inspected_tools.as_ref().map_or(0, Vec::len);
        remove_registered(&state, view.folder).unwrap();
        assert_eq!(view.service.as_deref(), Some("context7"));
        println!("Hosted Context7 tools: {tools}");
        assert!(tools > 0);
    }

    #[tokio::test]
    #[ignore = "Public GitHub repository search"]
    async fn github_live_search() {
        let matches = github_search("context7 mcp".into()).await.unwrap();
        assert!(
            matches
                .iter()
                .any(|item| item["repo"] == "upstash/context7")
        );
    }

    #[tokio::test]
    #[ignore = "Downloads public manifests and one skill into an isolated profile. No npm execution."]
    async fn github_live() {
        let tmp = tempfile::tempdir().unwrap();
        let state = AppState::load(tmp.path().join("sessions.json")).unwrap();
        for (repo, path) in [
            ("anthropics/skills", "skills/frontend-design/SKILL.md"),
            ("modelcontextprotocol/servers", "src/memory/server.json"),
        ] {
            let catalog = github_catalog(repo.into(), "HEAD".into()).await.unwrap();
            assert!(
                catalog["paths"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|p| p == path)
            );
            let source = || Source {
                repo: repo.into(),
                path: path.into(),
                sha: catalog["sha"].as_str().unwrap().into(),
            };
            let review = github_review(source()).await.unwrap();
            println!("{repo} {review}");
            if review["kind"] == "server" {
                assert!(
                    review["target"]
                        .as_str()
                        .unwrap()
                        .contains("@modelcontextprotocol/server-memory@")
                );
                continue;
            }
            let hash = review["hash"].as_str().unwrap();
            assert!(
                install_source(&state, source(), "invalid".into())
                    .await
                    .is_err()
            );
            let view = install_source(&state, source(), hash.into()).await.unwrap();
            assert!(view.enabled);
            assert_eq!(view.skills[0].name, "frontend-design");
            let second = install_source(&state, source(), hash.into()).await.unwrap();
            assert_eq!(view.folder, second.folder);
            remove_registered(&state, view.folder).unwrap();
        }
    }
}
