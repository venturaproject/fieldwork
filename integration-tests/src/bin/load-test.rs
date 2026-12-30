use reqwest::Client;
use serde_json::{Value, json};
use std::{
    env,
    net::{Ipv4Addr, TcpListener},
    process::{Command, Output},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::task::JoinSet;
use uuid::Uuid;

const AGENT_TOKEN: &str = "fieldwork-load-agent";

fn free_port() -> Result<u16, String> {
    TcpListener::bind(("127.0.0.1", 0))
        .and_then(|listener| listener.local_addr())
        .map(|address| address.port())
        .map_err(|error| error.to_string())
}

fn networks_overlap(left: &str, right: &str) -> bool {
    fn network(value: &str) -> Option<(u32, u32)> {
        let (ip, prefix) = value.trim().split_once('/')?;
        let ip: Ipv4Addr = ip.parse().ok()?;
        let prefix: u32 = prefix.parse().ok()?;
        if prefix > 32 {
            return None;
        }
        let mask = if prefix == 0 {
            0
        } else {
            u32::MAX << (32 - prefix)
        };
        Some((u32::from(ip) & mask, mask))
    }

    match (network(left), network(right)) {
        (Some((left_net, left_mask)), Some((right_net, right_mask))) => {
            (left_net & right_mask) == right_net || (right_net & left_mask) == left_net
        }
        _ => false,
    }
}

fn free_subnet() -> Result<String, String> {
    let output = Command::new("docker")
        .args(["network", "ls", "-q"])
        .output()
        .map_err(|error| format!("could not list Docker networks: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    let ids = String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let mut existing = Vec::new();
    if !ids.is_empty() {
        let output = Command::new("docker")
            .args([
                "network",
                "inspect",
                "--format",
                "{{range .IPAM.Config}}{{println .Subnet}}{{end}}",
            ])
            .args(ids)
            .output()
            .map_err(|error| format!("could not inspect Docker networks: {error}"))?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).into_owned());
        }
        existing.extend(
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .map(str::trim)
                .filter(|subnet| !subnet.is_empty())
                .map(str::to_owned),
        );
    }
    for third_octet in 0..=255 {
        let candidate = format!("10.243.{third_octet}.0/24");
        if existing
            .iter()
            .all(|used| !networks_overlap(&candidate, used))
        {
            return Ok(candidate);
        }
    }
    Err("no free subnet remains in 10.243.0.0/16".into())
}

fn parameter(name: &str, default: usize, maximum: usize) -> Result<usize, String> {
    let value = env::var(name)
        .ok()
        .map(|value| {
            value
                .parse::<usize>()
                .map_err(|_| format!("{name} must be a positive integer"))
        })
        .transpose()?
        .unwrap_or(default);
    if value == 0 || value > maximum {
        return Err(format!("{name} must be between 1 and {maximum}"));
    }
    Ok(value)
}

fn compose(project: &str, port: u16, subnet: &str, args: &[&str]) -> Result<Output, String> {
    Command::new("docker")
        .args([
            "compose",
            "-f",
            "compose.yml",
            "-f",
            "compose.load.yml",
            "-p",
            project,
        ])
        .args(args)
        .current_dir(env!("CARGO_MANIFEST_DIR").trim_end_matches("/integration-tests"))
        .env("FIELDWORK_LOAD_CENTRAL_PORT", port.to_string())
        .env("FIELDWORK_LOAD_SUBNET", subnet)
        .output()
        .map_err(|error| format!("could not run isolated load Compose project: {error}"))
}

fn check_compose(project: &str, port: u16, subnet: &str, args: &[&str]) -> Result<(), String> {
    let output = compose(project, port, subnet, args)?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "docker compose {} failed:\n{}{}",
            args.join(" "),
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ))
    }
}

async fn run_load(
    url: &str,
    operations: usize,
    concurrency: usize,
    report_path: Option<&str>,
) -> Result<(), String> {
    let client = Client::builder()
        .pool_max_idle_per_host(concurrency)
        .build()
        .map_err(|error| error.to_string())?;
    let sequence_response = client
        .get(format!("{url}/api/v1/sync/sequence"))
        .header("x-fieldwork-agent-token", AGENT_TOKEN)
        .send()
        .await
        .map_err(|error| format!("could not get initial sequence: {error}"))?;
    if !sequence_response.status().is_success() {
        return Err(format!(
            "initial sequence returned {}",
            sequence_response.status()
        ));
    }
    let next_sequence: i64 = sequence_response
        .json::<Value>()
        .await
        .map_err(|error| error.to_string())?
        .get("next_sequence")
        .and_then(Value::as_i64)
        .ok_or("central returned an invalid next sequence")?;

    let run_id = Uuid::new_v4();
    let wall_start = Instant::now();
    let mut tasks = JoinSet::new();
    let mut next_operation = 0;
    let mut latencies = Vec::with_capacity(operations);
    let mut errors = Vec::new();
    let mut succeeded = 0;

    while next_operation < operations && tasks.len() < concurrency {
        spawn_operation(
            &mut tasks,
            client.clone(),
            url.to_owned(),
            run_id,
            next_sequence,
            next_operation,
        );
        next_operation += 1;
    }
    while let Some(joined) = tasks.join_next().await {
        let (elapsed, result) =
            joined.map_err(|error| format!("load request task failed: {error}"))?;
        latencies.push(elapsed.as_secs_f64() * 1000.0);
        match result {
            Ok(()) => succeeded += 1,
            Err(error) if errors.len() < 20 => errors.push(error),
            Err(_) => {}
        }
        if next_operation < operations {
            spawn_operation(
                &mut tasks,
                client.clone(),
                url.to_owned(),
                run_id,
                next_sequence,
                next_operation,
            );
            next_operation += 1;
        }
    }
    let elapsed = wall_start.elapsed().as_secs_f64();
    latencies.sort_by(f64::total_cmp);
    let percentile = |p: f64| {
        if latencies.is_empty() {
            0.0
        } else {
            latencies[((latencies.len() as f64 * p).ceil() as usize)
                .saturating_sub(1)
                .min(latencies.len() - 1)]
        }
    };
    let report = json!({
        "run_id": run_id,
        "target": "isolated local central API",
        "operations_requested": operations,
        "operations_succeeded": succeeded,
        "operations_failed": operations - succeeded,
        "concurrency": concurrency,
        "duration_seconds": elapsed,
        "throughput_ops_per_second": succeeded as f64 / elapsed,
        "latency_ms": {
            "p50": percentile(0.50),
            "p95": percentile(0.95),
            "p99": percentile(0.99),
            "max": latencies.last().copied().unwrap_or_default()
        },
        "sample_errors": errors
    });
    let serialized = serde_json::to_string_pretty(&report).map_err(|error| error.to_string())?;
    println!("{serialized}");
    if let Some(path) = report_path {
        std::fs::write(path, &serialized)
            .map_err(|error| format!("could not write report {path}: {error}"))?;
    }
    if succeeded != operations {
        return Err(format!("{succeeded}/{operations} operations succeeded"));
    }
    Ok(())
}

fn spawn_operation(
    tasks: &mut JoinSet<(Duration, Result<(), String>)>,
    client: Client,
    url: String,
    run_id: Uuid,
    next_sequence: i64,
    index: usize,
) {
    tasks.spawn(async move {
        let start = Instant::now();
        let operation_id = Uuid::new_v4();
        let work_order_id = Uuid::new_v4();
        let response = client
            .post(format!("{url}/api/v1/sync/operations"))
            .header("x-fieldwork-agent-token", AGENT_TOKEN)
            .json(&json!({
                "operation_id": operation_id,
                "branch_id": "branch-1",
                "sequence": next_sequence + index as i64,
                "operation_type": "work_order.created",
                "payload": {
                    "work_order_id": work_order_id,
                    "description": format!("load-test-{run_id}-{index}")
                }
            }))
            .send()
            .await;
        let result = match response {
            Ok(response) if response.status().is_success() => {
                match response.json::<Value>().await {
                    Ok(receipt)
                        if receipt["outcome"].as_str() == Some("accepted")
                            || receipt["outcome"].as_str() == Some("duplicate") =>
                    {
                        Ok(())
                    }
                    Ok(receipt) => Err(format!("unexpected receipt: {receipt}")),
                    Err(error) => Err(format!("invalid receipt: {error}")),
                }
            }
            Ok(response) => Err(format!("HTTP {}", response.status())),
            Err(error) => Err(error.to_string()),
        };
        (start.elapsed(), result)
    });
}

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("load test failed: {error}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), String> {
    let operations = parameter("FIELDWORK_LOAD_OPERATIONS", 1_000, 100_000)?;
    let concurrency = parameter("FIELDWORK_LOAD_CONCURRENCY", 32, 1_024)?;
    let port = free_port()?;
    let subnet = free_subnet()?;
    let project = format!(
        "fieldwork-load-{}-{:x}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    );
    println!("Starting isolated load project: {operations} operations, concurrency {concurrency}.");
    check_compose(
        &project,
        port,
        &subnet,
        &["up", "-d", "postgres", "central"],
    )?;
    let url = format!("http://127.0.0.1:{port}");
    let client = Client::new();
    let ready = tokio::time::timeout(Duration::from_secs(300), async {
        loop {
            if client
                .get(format!("{url}/health"))
                .send()
                .await
                .is_ok_and(|response| response.status().is_success())
            {
                break;
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    })
    .await
    .is_ok();
    let result = if ready {
        run_load(
            &url,
            operations,
            concurrency,
            env::var("FIELDWORK_LOAD_REPORT").ok().as_deref(),
        )
        .await
    } else {
        Err("central did not become ready in 300 seconds".into())
    };
    if let Err(error) = &result {
        if let Ok(logs) = compose(
            &project,
            port,
            &subnet,
            &["logs", "--tail=100", "postgres", "central"],
        ) {
            eprintln!("{}", String::from_utf8_lossy(&logs.stdout));
        }
        eprintln!("{error}");
    }
    let cleanup = compose(
        &project,
        port,
        &subnet,
        &["down", "--volumes", "--remove-orphans"],
    )?;
    if !cleanup.status.success() {
        return Err(format!(
            "could not clean up isolated load project:\n{}",
            String::from_utf8_lossy(&cleanup.stderr)
        ));
    }
    result
}
