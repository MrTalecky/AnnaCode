// Only literal Go test names are an exact expectation. Never guess the
// intended test from an arbitrary -run regular expression.
use std::collections::BTreeSet;

pub(super) fn requested(prompt: &str) -> BTreeSet<String> {
    prompt
        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '/')
        .filter(|s| {
            s.strip_prefix("Test")
                .and_then(|tail| tail.chars().next())
                .is_some_and(|c| c.is_uppercase() || c == '_' || c.is_ascii_digit())
        })
        .map(str::to_owned)
        .collect()
}

pub(super) fn passed(output: &str, required: &BTreeSet<String>) -> bool {
    // run_check saves at most 16,000 output characters after the exit header.
    if output.contains("[Output truncated")
        || output
            .strip_prefix("exit status: 0\n")
            .is_some_and(|body| body.chars().count() >= 16_000)
    {
        return false;
    }
    let mut passed = BTreeSet::new();
    let mut package_ok = false;
    let mut skipped = false;
    for line in output.lines() {
        let line = line.trim();
        let event = if line.starts_with('{') {
            let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
                continue;
            };
            let action = value["Action"].as_str().unwrap_or_default();
            if action == "pass" && value.get("Test").is_none() && value["Package"].is_string() {
                package_ok = true;
            }
            if action == "fail" {
                return false;
            }
            if !matches!(action, "pass" | "skip") {
                continue;
            }
            value["Test"]
                .as_str()
                .map(|name| (action == "pass", name.to_owned()))
        } else {
            if line.split_whitespace().next() == Some("ok")
                && !line.contains("[no tests to run]")
                && !line.contains("[no test files]")
            {
                package_ok = true;
            }
            if line.starts_with("--- FAIL:") {
                return false;
            }
            line.strip_prefix("--- PASS: ")
                .map(|s| (true, s))
                .or_else(|| line.strip_prefix("--- SKIP: ").map(|s| (false, s)))
                .and_then(|(ok, rest)| {
                    rest.split_whitespace()
                        .next()
                        .map(|name| (ok, name.to_owned()))
                })
        };
        if let Some((ok, name)) = event {
            if ok {
                passed.insert(name);
            } else {
                skipped = true;
                if required.contains(&name) {
                    return false;
                }
            }
        }
    }
    package_ok && (!skipped || !passed.is_empty()) && required.is_subset(&passed)
}

#[test]
#[ignore = "Requires Go and a loopback socket"]
fn live_service_skip_and_recovery() {
    use std::{io::Write, net::TcpListener, process::Command};
    let root = tempfile::tempdir().unwrap();
    let test = root.path().join("probe_test.go");
    std::fs::write(
        &test,
        r#"package probe
import ("testing"; "net"; "os"; "io")
func TestOther(t *testing.T) {}
func TestService(t *testing.T) {
    address := os.Getenv("PROBE_ADDRESS")
    if address == "" { t.Skip("offline") }
    c, err := net.Dial("tcp", address)
    if err != nil { t.Fatal(err) }
    defer c.Close()
    data, err := io.ReadAll(c)
    if err != nil || string(data) != "Ready" { t.Fatal("wrong response") }
}
"#,
    )
    .unwrap();
    let required = requested("go test -run ^TestService$");
    assert_eq!(required.len(), 1);
    for mode in ["-v", "-json"] {
        for online in [false, true] {
            let mut process = Command::new("go");
            process
                .current_dir(root.path())
                .args(["test", "-race", "-count=1", mode, "probe_test.go"])
                .env_remove("PROBE_ADDRESS")
                .env("GOWORK", "off");
            if online {
                let socket = TcpListener::bind("127.0.0.1:0").unwrap();
                process.env("PROBE_ADDRESS", socket.local_addr().unwrap().to_string());
                std::thread::spawn(move || {
                    socket.accept().unwrap().0.write_all(b"Ready").unwrap();
                });
            }
            let run = process.output().unwrap();
            assert!(
                run.status.success(),
                "{}",
                String::from_utf8_lossy(&run.stderr)
            );
            let log = String::from_utf8(run.stdout).unwrap();
            assert_eq!(passed(&log, &required), online, "{log}");
        }
    }
}

#[test]
fn exit_zero_with_an_unrelated_pass_does_not_cover_a_required_skip() {
    let required = requested("go test -v -run TestService");
    let log = "exit status: 0\n--- PASS: TestOther (0.01s)\n--- SKIP: TestService (0.00s)\nok  tests 0.1s";
    assert!(!passed(log, &required));
    assert!(passed(&log.replace("SKIP:", "PASS:"), &required));
}
