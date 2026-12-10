#![cfg(unix)]

use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    net::Shutdown,
    os::unix::{net::UnixStream, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

struct Worker(Child);

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn wait_for<T>(mut inspect: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        if let Some(value) = inspect() {
            return value;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for the fixture"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

fn worker(journal: &Path) -> (Worker, PathBuf) {
    let mut child = Worker(
        Command::new(env!("CARGO_BIN_EXE_annacode"))
            .process_group(0)
            .arg("--project-command-worker")
            .arg(journal)
            .stdin(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let endpoint = wait_for(|| {
        assert!(
            child.0.try_wait().unwrap().is_none(),
            "worker exited during startup"
        );
        let address: PathBuf =
            serde_json::from_slice(&fs::read(journal.join("endpoint")).ok()?).ok()?;
        UnixStream::connect(&address).ok()?;
        Some(address)
    });
    (child, endpoint)
}

fn call(endpoint: &Path, workspace: &Path, operation: Value) -> String {
    let mut stream = UnixStream::connect(endpoint).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
        .write_all(
            &serde_json::to_vec(&json!({
                "version":1,"session":"fixture","workspace":workspace,"operation":operation
            }))
            .unwrap(),
        )
        .unwrap();
    stream.shutdown(Shutdown::Write).unwrap();
    serde_json::from_reader::<_, Result<String, String>>(stream)
        .unwrap()
        .unwrap()
}

fn start(endpoint: &Path, workspace: &Path, script: &str, interactive: bool) -> u64 {
    let response: Value = serde_json::from_str(&call(endpoint, workspace, json!({
        "Start":{"executable":"/bin/sh","args":{
            "executable":"sh","args":["-c",script],"timeout_seconds":15,"interactive":interactive
        }}
    }))).unwrap();
    response["process_id"].as_u64().unwrap()
}

fn read(endpoint: &Path, workspace: &Path, id: u64) -> Value {
    serde_json::from_str(&call(
        endpoint,
        workspace,
        json!({
            "Read":{"process_id":id,"after":0,"wait_ms":0}
        }),
    ))
    .unwrap()
}

#[test]
fn crash_stops_the_group_and_recovery_does_not_repeat_the_command() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = directory.path().join("workspace");
    fs::create_dir(&workspace).unwrap();
    let journal = directory.path().join("journal");
    let (mut original, endpoint) = worker(&journal);
    let id = start(
        &endpoint,
        &workspace,
        "echo ready; (sleep 3; touch orphan-marker) & wait",
        false,
    );
    wait_for(|| {
        let path = journal.join(format!("{id}.json"));
        let saved: Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
        (saved["output"]["tail"][0]["text"] == "ready\n").then_some(())
    });
    original.0.kill().unwrap();
    original.0.wait().unwrap();

    let (_recovered, endpoint) = worker(&journal);
    let saved = read(&endpoint, &workspace, id);
    assert_eq!(saved["status"], json!({"state":"interrupted"}));
    assert_eq!(saved["output"][0]["text"], "ready\n");
    let list: Value = serde_json::from_str(&call(&endpoint, &workspace, json!("List"))).unwrap();
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["process_id"], id);
    assert_eq!(list[0]["running"], false);

    let next = start(
        &endpoint,
        &workspace,
        "IFS= read -r line; printf '%s\\n' \"$line\"; exit 7",
        true,
    );
    assert_ne!(next, id);
    call(
        &endpoint,
        &workspace,
        json!({
            "Write":{"process_id":next,"text":"still connected\n","close":true}
        }),
    );
    let done = wait_for(|| {
        let snapshot = read(&endpoint, &workspace, next);
        (snapshot["status"]["state"] != "running").then_some(snapshot)
    });
    assert_eq!(done["status"], json!({"state":"exited","exit_code":7}));
    assert_eq!(done["output"][0]["text"], "still connected\n");

    thread::sleep(Duration::from_millis(3200));
    assert!(!workspace.join("orphan-marker").exists());
}
