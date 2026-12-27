// Typed observations only. Do not retain argv, raw console output or credentials.
use crate::{ToolCall, workspace::Check};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Observation {
    pub key: String,
    pub head: Option<String>,
    pub environment: String,
    pub runner: String,
    pub targets: Vec<String>,
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub cause: Option<crate::recovery_blocker::Cause>,
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub machine_option: Option<u16>,
    pub symptoms: VecDeque<String>,
}

impl Observation {
    // Omit opaque ledger keys and workspace fingerprints from model context.
    pub fn context(&self)->serde_json::Value {
        serde_json::json!({"environment":self.environment,"runner":self.runner,"targets":self.targets,
            "head":self.head,"symptoms":self.symptoms,"diagnostic":self.cause,"machine_option":self.machine_option.map(|bits|format!("-m{bits}"))})
    }
}

fn safe_target(word: &str) -> bool {
    word.len() <= 110
        && (crate::code_findings::safe(word.trim_end_matches("/...").trim_start_matches("./"))
            || word == "./...")
        && (word.starts_with("./") || word.starts_with("Test") || word.ends_with("_test.go"))
        && !word.contains("../")
        && word
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"./_-".contains(&b))
}

// Only unquoted operators start another simple command. Never evaluate script text.
fn segments(script: &str) -> impl Iterator<Item = &str> {
    let mut quote = None;
    let mut escape = false;
    script.split(move |c: char| {
        if escape {
            escape = false;
            return false;
        }
        if c == '\\' && quote != Some('\'') {
            escape = true;
            return false;
        }
        if quote == Some(c) {
            quote = None;
            return false;
        }
        if quote.is_some() {
            return false;
        }
        if matches!(c, '\'' | '"' | '`') {
            quote = Some(c);
            return false;
        }
        matches!(c, ';' | '&' | '|' | '\n')
    })
}

// A single, literal runner followed by a display filter can be verified by
// rerunning the exact argv without the filter. Keep container and workdir.
// Never execute this projection or generalize an opaque shell expression.
pub fn verification_key(c: &Check) -> String {
    fn direct(c: &Check) -> Option<Check> {
        let mut d = c.clone();
        let script = d.args.pop()?;
        // A diagnostic echo describes the filter, not the runner. Strip only
        // this exact suffix for identity, never for execution or verification.
        let script = script.trim_end();
        let script = script
            .strip_suffix("; echo RC=$?")
            .or_else(|| script.strip_suffix("; echo EXIT=$?"))
            .unwrap_or(script);
        if d.args.pop()? != "-c" || script.contains(['\n', '&', ';']) {
            return None;
        }
        let (command, filter) = script.split_once('|')?;
        let mut tail = filter.split_ascii_whitespace();
        if !matches!(tail.next()?, "tail" | "head")
            || !tail.all(|s| s == "-n" || s.trim_start_matches('-').parse::<u32>().is_ok())
        {
            return None;
        }
        if !command
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" ./_-".contains(&b))
        {
            return None;
        }
        let words: Vec<_> = command.split_ascii_whitespace().collect();
        runner(&words)?;
        if matches!(d.executable.as_str(), "sh" | "bash" | "zsh") && d.args.is_empty() {
            d.executable = words[0].to_owned();
            d.args.extend(words[1..].iter().map(|s| s.to_string()));
        } else if matches!(d.executable.as_str(), "docker" | "podman")
            && matches!(d.args.pop()?.as_str(), "sh" | "bash" | "zsh")
        {
            d.args.extend(words.iter().map(|s| s.to_string()));
        } else {
            return None;
        }
        Some(d)
    }
    direct(c).as_ref().unwrap_or(c).receipt_hash()
}

// Recognise command positions only. A quoted search expression, a filename
// or a later echo must never become a test target in the journal.
fn invocation(argv: &[&str]) -> Option<(String, Vec<String>)> {
    let mut words = argv;
    if matches!(words.first(), Some(&"docker" | &"podman")) {
        let start = words.iter().position(|w| matches!(*w, "exec" | "run"))?;
        words = &words[start + 1..];
        while let [flag, rest @ ..] = words {
            if !flag.starts_with('-') {
                break;
            }
            words = match *flag {
                "-w" | "--workdir" | "-v" | "--volume" | "-e" | "--env" | "-u" | "--user"
                | "--name" | "--platform" | "--network" | "--mount" => rest.get(1..)?,
                _ => rest,
            };
        }
        words = words.get(1..)?; // image/container
    }
    if words.first() == Some(&"env") {
        words = &words[1..];
    }
    while words.first().is_some_and(|s| s.contains('=')) {
        words = &words[1..];
    }
    let program = words.first()?.rsplit('/').next()?;
    if matches!(program, "sh" | "bash" | "zsh") {
        let script = words
            .windows(2)
            .find(|p| p[0].starts_with('-') && p[0].ends_with('c'))?[1];
        for part in segments(script) {
            let cmd: Vec<_> = part
                .split_whitespace()
                .skip_while(|w| w.contains('='))
                .collect();
            if let Some(found) = runner(&cmd) {
                return Some(found);
            }
        }
        return None;
    }
    runner(words)
}

fn runner(words: &[&str]) -> Option<(String, Vec<String>)> {
    let (name, args) = match words {
        ["go", "test" | "vet", rest @ ..]
        | ["cargo" | "npm" | "pnpm" | "yarn", "test", rest @ ..] => (words[..2].join(" "), rest),
        ["pytest", rest @ ..] => ("pytest".to_owned(), rest),
        [python, "-m", "pytest" | "unittest", rest @ ..] if python.starts_with("python") => {
            (words[2].to_owned(), rest)
        }
        _ => return None,
    };
    Some((
        name,
        args.iter()
            .filter(|w| safe_target(w))
            .take(6)
            .map(|w| w.to_string())
            .collect(),
    ))
}

pub fn observation(call: &ToolCall, result: &str, head: Option<String>) -> Option<Observation> {
    if call.name != "run_check" {
        return None;
    }
    let c: Check = serde_json::from_str(&call.arguments).ok()?;
    // A search pattern containing "go test" is not a test invocation.
    let wrapper = matches!(
        c.executable.as_str(),
        "docker" | "podman" | "env" | "sh" | "zsh" | "bash"
    );
    if !wrapper
        && !result.starts_with("Command not found on PATH: ")
        && !crate::code_completion::is_verification_command(call)
        && !(c.executable == "go" && c.args.first().is_some_and(|s| s == "vet"))
    {
        return None;
    }
    if matches!(c.executable.as_str(), "docker" | "podman")
        && !matches!(crate::code_findings::subcommand(&c), Some("run" | "exec"))
    {
        return None;
    }
    let argv: Vec<_> = std::iter::once(c.executable.as_str())
        .chain(c.args.iter().map(String::as_str))
        .collect();
    let (runner, targets) = invocation(&argv)?;
    let mut symptoms = VecDeque::new();
    crate::recovery_evidence::observe(&mut symptoms, result);
    if let Some(reason) = failure(result) {
        symptoms.push_front(reason.into());
    }
    symptoms.truncate(8);
    Some(Observation {
        key: verification_key(&c),
        head,
        environment: crate::code_completion::environment(call).into(),
        runner,
        targets,
        machine_option:crate::recovery_blocker::machine_option(result),
        cause:crate::recovery_blocker::Cause::classify(result),
        symptoms,
    })
}

pub fn failure(output: &str) -> Option<&'static str> {
    for line in output.lines().map(str::trim) {
        if line.contains("[build failed]") || line.starts_with("error: could not compile") {
            return Some("build failed before test execution");
        }
        if line.starts_with("panic: test timed out") {
            return Some("test timeout");
        }
        if line.starts_with("panic: runtime error:") {
            return Some("runtime panic");
        }
        if line.starts_with("Verification failed (") && line.ends_with("despite outer exit 0.") {
            return Some("inner command failed");
        }
        if line.starts_with("--- FAIL:")
            || line.starts_with("FAIL\t")
            || line == "FAIL"
            || line.starts_with("test result: FAILED")
            || line.starts_with("FAILED (")
        {
            return Some("test failure");
        }
        if ["EXIT=", "RC="].iter().any(|prefix| {
            line.strip_prefix(prefix)
                .and_then(|n| n.parse::<i32>().ok())
                .is_some_and(|n| n != 0)
        }) {
            return Some("inner command failed");
        }
        if line.ends_with(": not found") || line.ends_with(": command not found") {
            return Some("executable unavailable");
        }
    }
    None
}

// A shell pipeline reports the final filter's status. Do not rewrite shell text
// or execute an inferred command. Let the model submit an explicit argv instead.
pub fn masked(c: &Check) -> bool {
    std::iter::once(&c.executable)
        .chain(c.args.iter())
        .zip(c.args.iter())
        .any(|(prog, arg)| {
            matches!(prog.rsplit('/').next(), Some("sh" | "bash" | "zsh"))
                && arg.starts_with('-')
                && arg.ends_with('c')
        })
        && c.args
            .iter()
            .any(|a| a.contains('|') || a.contains(';') || a.contains('\n'))
}

pub fn hint(c: &Check) -> Option<&'static str> {
    let first = c.args.first()?.as_str();
    match (c.executable.as_str(), first) {
        ("go", "--version") => Some("Go uses the version subcommand without flags."),
        ("git", "rev-parse")
            if c.args.iter().any(|x| x == "--short")
                && c.args.iter().any(|x| x == "--abbrev-ref") =>
        {
            Some("Get the revision and the branch in separate git rev-parse calls.")
        }
        ("git", "grep")
            if c.args
                .iter()
                .take_while(|x| x.as_str() != "--")
                .any(|x| x.starts_with("--include=")) =>
        {
            Some("git grep accepts pathspecs after -- instead of --include.")
        }
        ("docker" | "podman", "-a") => Some(
            "Supply a container subcommand before its flags. To inspect a file, use read_file.",
        ),
        ("sed", "head" | "tail") if c.args.get(1).is_some_and(|s| s == "-n") => {
            Some("Use read_file with offset and limit or run the intended program directly.")
        }
        ("sh" | "bash" | "zsh", "head" | "tail") if c.args.get(1).is_some_and(|s| s == "-n") => {
            Some("A shell takes a script path here. Use read_file with offset and limit instead.")
        }
        _ => None,
    }
}
