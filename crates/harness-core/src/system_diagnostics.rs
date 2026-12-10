use std::{
    collections::BTreeMap,
    path::Path,
    process::Stdio,
    time::{Duration, Instant},
};

use serde::Deserialize;
use serde_json::{Value, json};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

use crate::{ToolCall, ToolSpec, Workspace, tool_result::ToolFailure};

pub(crate) const TOOL: &str = "inspect_macos";

pub(crate) fn spec() -> ToolSpec {
    ToolSpec {
        name: TOOL,
        description: "Run requested read-only macOS checks. Storage measures the project volume or macOS Data volume. For a service, use the exact HTTP, HTTPS, or tcp://host:port endpoint written by the user in this message. load_detail takes repeated CPU snapshots and reports persistent contributors by executable name without paths or PIDs. Use check_project_commands for CLI availability.",
        schema: json!({"type":"object","properties":{
            "check":{"type":"string","enum":["storage","memory","processes","load","load_detail","network","service","version","summary"]},
            "endpoint":{"type":"string","description":"Required for the service check. No credentials, query, or fragment."},
            "sample_seconds":{"type":"integer","minimum":4,"maximum":30,"description":"Sampling window for load_detail. Default: 10 seconds."}
        },"required":["check"],"additionalProperties":false}),
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Check {
    Storage,
    Memory,
    Processes,
    Load,
    LoadDetail,
    Network,
    Service,
    Version,
    Summary,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    check: Check,
    endpoint: Option<String>,
    sample_seconds: Option<u64>,
}

pub(crate) async fn execute(
    workspace: Option<&Workspace>,
    call: &ToolCall,
    user_prompt: &str,
    cancel: &CancellationToken,
) -> Result<String, ToolFailure> {
    let Request {
        check,
        endpoint,
        sample_seconds,
    } = serde_json::from_str(&call.arguments).map_err(|error| error.to_string())?;
    if !cfg!(target_os = "macos") {
        return Err("macOS diagnostics are unavailable on this operating system.".into());
    }
    if endpoint.is_some() && !matches!(check, Check::Service)
        || sample_seconds.is_some() && !matches!(check, Check::LoadDetail)
    {
        return Err(
            "Supply endpoint only for service and sample_seconds only for load_detail.".into(),
        );
    }
    let endpoint = match check {
        Check::Service => Some(crate::diagnostic_service::requested_endpoint(
            endpoint
                .as_deref()
                .ok_or("Service diagnostics require the endpoint from the current user request.")?,
            user_prompt,
        )?),
        _ => None,
    };
    let seconds = sample_seconds.unwrap_or(10);
    if !(4..=30).contains(&seconds) {
        return Err("Choose a sampling window of 4 to 30 seconds.".into());
    }
    let report = tokio::select! {
        biased;
        _ = cancel.cancelled() => return Err(ToolFailure::canceled()),
        report = async {
            match check {
                Check::Service => json!({"service": crate::diagnostic_service::probe(endpoint.expect("validated endpoint")).await}),
                Check::LoadDetail => json!({"load_detail": load_detail(seconds).await}),
                check => inspect(workspace, check).await,
            }
        } => report,
    };
    Ok(report.to_string())
}

async fn inspect(workspace: Option<&Workspace>, check: Check) -> Value {
    match check {
        Check::Storage => json!({"storage": storage(workspace).await}),
        Check::Memory => json!({"memory": memory().await}),
        Check::Processes => json!({"processes": processes().await}),
        Check::Load => json!({"load": load().await}),
        Check::Network => json!({"network": network().await}),
        Check::Version => json!({"macos": version().await}),
        Check::Service | Check::LoadDetail => {
            unreachable!("additional arguments handled by execute")
        }
        Check::Summary => {
            let (storage, memory, processes, macos) =
                tokio::join!(storage(workspace), memory(), processes(), version());
            json!({"storage": storage, "memory": memory, "processes": processes, "macos": macos})
        }
    }
}

async fn measure(
    executable: &'static str,
    args: &[&std::ffi::OsStr],
    source: &'static str,
    parse: impl FnOnce(&str) -> Option<Value>,
) -> Value {
    let output = tokio::time::timeout(
        Duration::from_secs(4),
        Command::new(executable)
            .env_clear()
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .args(args)
            .kill_on_drop(true)
            .output(),
    )
    .await;
    match output {
        Err(_) => json!({"status":"timed_out","source":source}),
        Ok(Err(error)) => {
            json!({"status":if error.kind() == std::io::ErrorKind::PermissionDenied { "permission_denied" } else { "unavailable" },"source":source})
        }
        Ok(Ok(output))
            if executable == "/usr/sbin/scutil"
                && output.status.code() == Some(1)
                && std::str::from_utf8(&output.stdout)
                    .is_ok_and(|text| text.trim() == "No DNS configuration available") =>
        {
            json!({"status":"measured","source":source,"values":parse_dns_configuration("No DNS configuration available")})
        }
        Ok(Ok(output)) if !output.status.success() => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let denied =
                stderr.contains("Permission denied") || stderr.contains("Operation not permitted");
            json!({"status":if denied { "permission_denied" } else { "failed" },"exit_code":output.status.code(),"source":source})
        }
        Ok(Ok(output)) => match std::str::from_utf8(&output.stdout).ok().and_then(parse) {
            Some(data) => json!({"status":"measured","source":source,"values":data}),
            None => json!({"status":"unrecognized_output","source":source}),
        },
    }
}

async fn storage(workspace: Option<&Workspace>) -> Value {
    let path = workspace.map_or(Path::new("/System/Volumes/Data"), Workspace::path);
    let mut reading = measure(
        "/bin/df",
        &["-Pk".as_ref(), path.as_os_str()],
        "df -Pk <volume>",
        parse_storage,
    )
    .await;
    reading["scope"] = json!(if workspace.is_some() {
        "project_volume"
    } else {
        "macos_data_volume"
    });
    reading
}

fn parse_storage(output: &str) -> Option<Value> {
    let row = output
        .lines()
        .nth(1)?
        .split_whitespace()
        .collect::<Vec<_>>();
    // POSIX df's three block counts precede the capacity field and mount point.
    let index = row.iter().enumerate().skip(4).find_map(|(i, column)| {
        let percent = column.strip_suffix('%')?.parse::<u64>().ok()?;
        row[i - 3..i]
            .iter()
            .all(|field| field.parse::<u64>().is_ok())
            .then_some((i, percent))
    })?;
    let (i, percent) = index;
    let bytes = |index: usize| row[index].parse::<u64>().ok()?.checked_mul(1024);
    Some(json!({
        "total_bytes": bytes(i-3)?, "used_bytes":bytes(i-2)?, "available_bytes":bytes(i-1)?, "capacity_percent":percent
    }))
}

async fn memory() -> Value {
    let args = ["-n".as_ref(), "hw.memsize".as_ref()];
    let (physical, counters) = tokio::join!(
        measure(
            "/usr/sbin/sysctl",
            &args,
            "sysctl -n hw.memsize",
            |output| Some(json!({"physical_bytes":output.trim().parse::<u64>().ok()?}))
        ),
        measure("/usr/bin/vm_stat", &[], "vm_stat", parse_vm_counters),
    );
    json!({"physical_memory":physical,"page_counters":counters,
        "interpretation":"These are kernel page counters. Free pages alone do not measure memory pressure."})
}

fn parse_vm_counters(output: &str) -> Option<Value> {
    let page_size = output
        .lines()
        .next()?
        .split_once("page size of ")?
        .1
        .split_whitespace()
        .next()?
        .parse::<u64>()
        .ok()?;
    let mut result = serde_json::Map::new();
    for line in output.lines().skip(1) {
        let Some((key, raw)) = line.split_once(':') else {
            continue;
        };
        let name = match key.trim() {
            "Pages free" => "free_bytes",
            "Pages active" => "active_bytes",
            "Pages inactive" => "inactive_bytes",
            "Pages wired down" => "wired_bytes",
            "Pages occupied by compressor" => "compressor_bytes",
            _ => continue,
        };
        let bytes = raw
            .trim()
            .trim_end_matches('.')
            .parse::<u64>()
            .ok()?
            .checked_mul(page_size)?;
        result.insert(name.into(), json!(bytes));
    }
    if !result.contains_key("free_bytes") {
        return None;
    }
    result.insert("page_size_bytes".into(), json!(page_size));
    Some(Value::Object(result))
}

async fn processes() -> Value {
    measure(
        "/bin/ps",
        &["-axo".as_ref(), "state=".as_ref()],
        "ps -axo state=",
        parse_process_states,
    )
    .await
}

fn parse_process_states(output: &str) -> Option<Value> {
    let (mut runnable, mut sleeping, mut stopped, mut zombie, mut other) = (0, 0, 0, 0, 0);
    for state in output.split_whitespace() {
        if !state
            .bytes()
            .all(|byte| byte.is_ascii_alphabetic() || b"+<>".contains(&byte))
        {
            return None;
        }
        match state.as_bytes()[0] {
            b'R' => runnable += 1,
            b'S' | b'I' => sleeping += 1,
            b'T' => stopped += 1,
            b'Z' => zombie += 1,
            _ => other += 1,
        }
    }
    let total = runnable + sleeping + stopped + zombie + other;
    (total > 0).then(|| {
        json!({"total":total,"runnable":runnable,"sleeping":sleeping,
        "stopped":stopped,"zombie":zombie,"other":other})
    })
}

async fn network() -> Value {
    let v4 = ["-rn".as_ref(), "-f".as_ref(), "inet".as_ref()];
    let v6 = ["-rn".as_ref(), "-f".as_ref(), "inet6".as_ref()];
    let dns_args = ["--dns".as_ref()];
    let (ipv4, ipv6, dns) = tokio::join!(
        measure(
            "/usr/sbin/netstat",
            &v4,
            "netstat -rn -f inet",
            parse_default_routes
        ),
        measure(
            "/usr/sbin/netstat",
            &v6,
            "netstat -rn -f inet6",
            parse_default_routes
        ),
        measure(
            "/usr/sbin/scutil",
            &dns_args,
            "scutil --dns",
            parse_dns_configuration
        ),
    );
    json!({"ipv4_routes":ipv4,"ipv6_routes":ipv6,"dns":dns,
        "interpretation":"These are local routing and resolver settings. Internet reachability and DNS lookup were not tested."})
}

fn parse_default_routes(output: &str) -> Option<Value> {
    let mut lines = output.lines();
    lines.find(|line| {
        line.split_whitespace()
            .take(3)
            .eq(["Destination", "Gateway", "Flags"])
    })?;
    let count = lines
        .filter(|line| line.split_whitespace().next() == Some("default"))
        .count();
    Some(json!({"default_route_count":count}))
}

fn parse_dns_configuration(output: &str) -> Option<Value> {
    let mut lines = output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty());
    let first = lines.next()?;
    if first == "No DNS configuration available" {
        return Some(
            json!({"resolver_count":0,"resolvers_with_nameservers":0,"scoped_resolver_count":0}),
        );
    }
    if first != "DNS configuration" {
        return None;
    }
    let (mut general, mut scoped, mut with_servers) = (0, 0, 0);
    let mut in_scope = false;
    let mut awaiting_nameserver = false;
    for line in lines {
        if line.starts_with("DNS configuration (") {
            in_scope = true;
            awaiting_nameserver = false;
        } else if line
            .strip_prefix("resolver #")
            .is_some_and(|number| number.parse::<u32>().is_ok())
        {
            if in_scope {
                scoped += 1;
            } else {
                general += 1;
            }
            awaiting_nameserver = true;
        } else if awaiting_nameserver && line.starts_with("nameserver[") {
            with_servers += 1;
            awaiting_nameserver = false;
        }
    }
    (general + scoped > 0).then(|| {
        json!({"resolver_count":general,
        "scoped_resolver_count":scoped,"resolvers_with_nameservers":with_servers})
    })
}

async fn load() -> Value {
    let average = ["-n".as_ref(), "vm.loadavg".as_ref()];
    let cores = ["-n".as_ref(), "hw.logicalcpu".as_ref()];
    let ps = ["-axo".as_ref(), "%cpu=".as_ref()];
    let (averages, logical_cpus, processes) = tokio::join!(
        measure(
            "/usr/sbin/sysctl",
            &average,
            "sysctl -n vm.loadavg",
            parse_load_averages
        ),
        measure(
            "/usr/sbin/sysctl",
            &cores,
            "sysctl -n hw.logicalcpu",
            |output| Some(json!({"logical_cpu_count":output.trim().parse::<u64>().ok()?}))
        ),
        measure("/bin/ps", &ps, "ps -axo %cpu=", parse_cpu_sample),
    );
    json!({"averages":averages,"logical_cpus":logical_cpus,"process_sample":processes,
        "interpretation":"Load averages are not CPU percentages. Process CPU is a snapshot; sustained load and its source require follow-up measurements."})
}

fn parse_load_averages(output: &str) -> Option<Value> {
    let values = output
        .trim()
        .strip_prefix('{')?
        .strip_suffix('}')?
        .split_whitespace()
        .map(str::parse::<f64>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    let [one, five, fifteen] = values.as_slice() else {
        return None;
    };
    values
        .iter()
        .all(|value| value.is_finite() && *value >= 0.0)
        .then(|| json!({"one_minute":one,"five_minutes":five,"fifteen_minutes":fifteen}))
}

fn parse_cpu_sample(output: &str) -> Option<Value> {
    let (mut sampled, mut above_ten, mut max) = (0_u64, 0_u64, 0.0_f64);
    for line in output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        let value = line.parse::<f64>().ok()?;
        if !value.is_finite() || value < 0.0 {
            return None;
        }
        sampled += 1;
        above_ten += u64::from(value >= 10.0);
        max = max.max(value);
    }
    (sampled > 0).then(|| {
        json!({"sampled_processes":sampled,
        "processes_at_or_above_ten_percent":above_ten,"highest_process_cpu_percent":max})
    })
}

type CpuSample = BTreeMap<(u32, String), f64>;

fn parse_process_sample(output: &str) -> Option<CpuSample> {
    let mut processes = CpuSample::new();
    for row in output.lines().map(str::trim).filter(|row| !row.is_empty()) {
        let (pid, rest) = row.split_once(char::is_whitespace)?;
        let (cpu, command) = rest.trim_start().split_once(char::is_whitespace)?;
        let numeric = cpu.parse::<f64>().ok()?;
        if !numeric.is_finite() || numeric < 0.0 {
            return None;
        }
        let name = Path::new(command.trim()).file_name()?.to_str()?;
        if name.is_empty() || name.chars().any(char::is_control) {
            continue;
        }
        processes.insert(
            (pid.parse().ok()?, name.chars().take(80).collect()),
            numeric,
        );
    }
    (!processes.is_empty()).then_some(processes)
}

fn persistent_cpu_sources(samples: &[CpuSample]) -> Vec<Value> {
    if samples.len() < 2 {
        return Vec::new();
    }
    let mut contributors = Vec::new();
    for (process, first) in &samples[0] {
        let cpu = samples[1..].iter().try_fold(*first, |total, sample| {
            let value = *sample.get(process)?;
            (value >= 10.0).then_some(total + value)
        });
        if let Some(total) = cpu.filter(|_| *first >= 10.0) {
            contributors.push((process.1.as_str(), total / samples.len() as f64));
        }
    }
    contributors
        .sort_by(|(a_name, a), (b_name, b)| b.total_cmp(a).then_with(|| a_name.cmp(b_name)));
    contributors
        .into_iter()
        .take(5)
        .map(|(name, mean)| {
            json!({"executable":name,
        "mean_cpu_percent":(mean*10.0).round()/10.0})
        })
        .collect()
}

async fn load_detail(seconds: u64) -> Value {
    let started = Instant::now();
    let interval = Duration::from_secs(seconds) / 2;
    let args = ["-ww".as_ref(), "-axo".as_ref(), "pid=,%cpu=,comm=".as_ref()];
    let mut samples = Vec::new();
    let mut readings = Vec::new();
    for index in 0..3 {
        if index != 0 {
            tokio::time::sleep_until((started + interval * index).into()).await;
        }
        let reading = measure("/bin/ps", &args, "ps -ww -axo pid=,%cpu=,comm=", |output| {
            let sample = parse_process_sample(output)?;
            let count = sample.len();
            samples.push(sample);
            Some(json!({"sampled_processes":count}))
        })
        .await;
        readings.push(reading);
    }
    json!({"elapsed_ms":started.elapsed().as_millis(),"successful_samples":samples.len(),
        "snapshots":readings,"persistent_cpu_contributors":persistent_cpu_sources(&samples),
        "interpretation":"Contributors used at least 10% CPU in every successful snapshot. If fewer than two snapshots succeeded, evidence is insufficient. This observation window does not prove a cause outside it or establish memory or I/O pressure."})
}

async fn version() -> Value {
    measure(
        "/usr/bin/sw_vers",
        &["-productVersion".as_ref()],
        "sw_vers -productVersion",
        |output| {
            let value = output.trim();
            (value.contains('.') && value.split('.').all(|part| part.parse::<u64>().is_ok()))
                .then(|| json!({"product_version":value}))
        },
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_uses_reported_available_space_and_drops_mount_details() {
        let output = "Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/test 100 80 10 92% /Volumes/Private Work\n";
        let result = parse_storage(output).unwrap();
        assert_eq!(
            result,
            json!({"total_bytes":102400,"used_bytes":81920,"available_bytes":10240,"capacity_percent":92})
        );
        assert!(parse_storage("unexpected output").is_none());
    }

    #[test]
    fn memory_uses_the_reported_page_size() {
        let result = parse_vm_counters("Mach Virtual Memory Statistics: (page size of 16384 bytes)\nPages free: 8.\nPages occupied by compressor: 4.\nPageouts: 99.").unwrap();
        assert_eq!(
            result,
            json!({"page_size_bytes":16384,"free_bytes":131072,"compressor_bytes":65536})
        );
        assert!(parse_vm_counters("page size of 16384 bytes\nPages free: invalid").is_none());
    }

    #[test]
    fn process_snapshot_counts_states_without_identity() {
        let data = parse_process_states("Rs+\nS\nI\nT\nZ\nU\n").unwrap();
        assert_eq!(
            data,
            json!({"total":6,"runnable":1,"sleeping":2,"stopped":1,"zombie":1,"other":1})
        );
        assert!(parse_process_states("123 private_process").is_none());
    }

    #[test]
    fn network_output_reports_only_counts_and_handles_absent_settings() {
        let table = "Routing tables\nInternet:\nDestination Gateway Flags Netif Expire\ndefault 192.0.2.1 UGSc en0\n127.0.0.1 127.0.0.1 UH lo0";
        assert_eq!(
            parse_default_routes(table),
            Some(json!({"default_route_count":1}))
        );
        assert_eq!(
            parse_default_routes("Destination Gateway Flags Netif Expire"),
            Some(json!({"default_route_count":0}))
        );
        assert!(parse_default_routes("Permission denied").is_none());
        let dns = "DNS configuration\nresolver #1\n nameserver[0] : 192.0.2.1\n nameserver[1] : 192.0.2.2\n resolver #2\n domain : private.test\nDNS configuration (for scoped queries)\nresolver #1\n nameserver[0] : 2001:db8::1";
        assert_eq!(
            parse_dns_configuration(dns),
            Some(
                json!({"resolver_count":2,"resolvers_with_nameservers":2,"scoped_resolver_count":1})
            )
        );
        assert_eq!(
            parse_dns_configuration("No DNS configuration available"),
            Some(
                json!({"resolver_count":0,"resolvers_with_nameservers":0,"scoped_resolver_count":0})
            )
        );
        assert!(parse_dns_configuration("unrecognized").is_none());
    }

    #[test]
    fn load_averages_and_cpu_samples_use_distinct_fields() {
        assert_eq!(
            parse_load_averages("{ 0.45 1.03 2.01 }"),
            Some(json!({"one_minute":0.45,"five_minutes":1.03,"fifteen_minutes":2.01}))
        );
        assert_eq!(
            parse_cpu_sample("0.0\n10.0\n245.5"),
            Some(json!({"sampled_processes":3,
            "processes_at_or_above_ten_percent":2,"highest_process_cpu_percent":245.5}))
        );
        assert!(parse_load_averages("{ NaN 0 0 }").is_none());
        assert!(parse_cpu_sample("125.0 my-app").is_none());
    }

    #[test]
    fn sustained_cpu_candidates_drop_spikes_and_hide_process_identity() {
        let first =
            parse_process_sample("12 42.0 /Users/private/Application Name\n13 56.0 /tmp/spike")
                .unwrap();
        let second =
            parse_process_sample("12 22.0 /Users/private/Application Name\n13 3.0 /tmp/spike")
                .unwrap();
        let third =
            parse_process_sample("12 26.0 /Users/private/Application Name\n14 93.0 /tmp/newcomer")
                .unwrap();
        assert!(persistent_cpu_sources(std::slice::from_ref(&first)).is_empty());
        assert_eq!(
            persistent_cpu_sources(&[first, second, third]),
            vec![json!({"executable":"Application Name","mean_cpu_percent":30.0})]
        );
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn repeated_native_sample_returns_three_readings() {
        let data = load_detail(4).await;
        assert_eq!(data["snapshots"].as_array().unwrap().len(), 3);
        assert!(data["elapsed_ms"].as_u64().unwrap() >= 4_000);
        for snapshot in data["snapshots"].as_array().unwrap() {
            assert!(
                matches!(
                    snapshot["status"].as_str(),
                    Some("measured" | "permission_denied")
                ),
                "unexpected probe state: {}",
                snapshot["status"]
            );
        }
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn local_network_and_load_keep_probe_statuses_separate() {
        let (network, load) = tokio::join!(network(), load());
        for (report, keys) in [
            (network, ["ipv4_routes", "ipv6_routes", "dns"]),
            (load, ["averages", "logical_cpus", "process_sample"]),
        ] {
            for key in keys {
                let status = report[key]["status"]
                    .as_str()
                    .expect("each probe has its own status");
                assert!(
                    matches!(status, "measured" | "permission_denied" | "unavailable"),
                    "{key}: {}",
                    report[key]
                );
                assert_eq!(report[key].get("values").is_some(), status == "measured");
            }
        }
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn standalone_chat_can_measure_its_mac_through_deferred_tools() {
        use crate::{
            Event, Extensions, Host, Message, Permission, Provider, Reply, TurnInput, run_session,
        };
        use std::sync::atomic::{AtomicUsize, Ordering};

        struct Desktop;
        impl Host for Desktop {
            fn system_diagnostics_available(&self) -> bool {
                true
            }
            fn emit(&self, _: Event) {}
            async fn approve(&self, _: Permission) -> bool {
                panic!("Read-only measurements must not ask for command execution approval.")
            }
        }

        #[derive(Default)]
        struct Model(AtomicUsize);
        impl Provider for Model {
            async fn complete(
                &self,
                messages: &[Message],
                tools: &[ToolSpec],
                _: impl FnMut(&str) + Send,
            ) -> Result<Reply, String> {
                let call = |id: &str, name: &str, arguments: Value| Reply {
                    calls: vec![ToolCall {
                        id: id.into(),
                        name: name.into(),
                        arguments: arguments.to_string(),
                    }],
                    ..Default::default()
                };
                match self.0.fetch_add(1, Ordering::Relaxed) {
                    0 => {
                        assert!(tools.iter().any(|tool| tool.name == "load_tools"));
                        assert!(!tools.iter().any(|tool| tool.name == TOOL));
                        Ok(call("load", "load_tools", json!({"names":[TOOL]})))
                    }
                    1 => {
                        assert!(tools.iter().any(|tool| tool.name == TOOL));
                        Ok(call("measure", TOOL, json!({"check":"storage"})))
                    }
                    2 => {
                        let data = messages
                            .iter()
                            .find_map(|message| match message {
                                Message::Tool { id, result } if id == "measure" => {
                                    serde_json::from_str::<Value>(result).ok()
                                }
                                _ => None,
                            })
                            .expect("storage evidence from the local tool");
                        assert_eq!(data["storage"]["scope"], "macos_data_volume");
                        assert_eq!(data["storage"]["status"], "measured");
                        assert!(data["storage"]["values"]["available_bytes"].is_u64());
                        Ok(Reply {
                            text: "Disk measurement complete.".into(),
                            ..Default::default()
                        })
                    }
                    _ => panic!("Unexpected model call"),
                }
            }
        }

        let model = Model::default();
        run_session(
            &model,
            None,
            &[],
            TurnInput {
                id: "local-disk".into(),
                prompt: "Check free disk space on this Mac.".into(),
                plan: false,
            },
            &Desktop,
            CancellationToken::new(),
            Extensions {
                defer_builtin_tools: true,
                context_window: Some(64_000),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(model.0.load(Ordering::Relaxed), 3);
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn local_probe_works_without_a_project_and_honors_cancel() {
        let call = ToolCall {
            id: "diagnostics".into(),
            name: TOOL.into(),
            arguments: r#"{"check":"version"}"#.into(),
        };
        let cancel = CancellationToken::new();
        let data: Value =
            serde_json::from_str(&execute(None, &call, "", &cancel).await.unwrap()).unwrap();
        assert_eq!(data["macos"]["status"], "measured");
        assert!(
            data["macos"]["values"]["product_version"]
                .as_str()
                .unwrap()
                .contains('.')
        );
        cancel.cancel();
        assert!(
            matches!(execute(None, &call, "", &cancel).await, Err(failure) if failure.status == crate::ToolStatus::Canceled)
        );
    }
}
