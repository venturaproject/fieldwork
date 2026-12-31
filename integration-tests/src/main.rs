use reqwest::{Client, Method, StatusCode, header, redirect::Policy};
use serde_json::{Value, json};
use sha2::Digest;
use std::{
    env,
    future::Future,
    net::{Ipv4Addr, TcpListener},
    process::{Command, Output},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

struct TestConfig {
    project: String,
    agent_url: String,
    proxy_admin_url: String,
    central_url: String,
    test_subnet: String,
    superadmin_token: String,
    agent_token: String,
    demo_email: String,
    demo_password: String,
}

fn free_port() -> Result<u16, String> {
    TcpListener::bind(("127.0.0.1", 0))
        .and_then(|listener| listener.local_addr())
        .map(|address| address.port())
        .map_err(|error| error.to_string())
}

fn parse_network(value: &str) -> Option<(u32, u32)> {
    let (address, prefix) = value.trim().split_once('/')?;
    let address: Ipv4Addr = address.parse().ok()?;
    let prefix: u32 = prefix.parse().ok()?;
    if prefix > 32 {
        return None;
    }
    let mask = if prefix == 0 {
        0
    } else {
        u32::MAX << (32 - prefix)
    };
    Some((u32::from(address) & mask, mask))
}

fn networks_overlap(left: &str, right: &str) -> bool {
    match (parse_network(left), parse_network(right)) {
        (Some((left_net, left_mask)), Some((right_net, right_mask))) => {
            (left_net & right_mask) == right_net || (right_net & left_mask) == left_net
        }
        _ => false,
    }
}

fn available_test_subnet() -> Result<String, String> {
    let networks = Command::new("docker")
        .args(["network", "ls", "-q"])
        .output()
        .map_err(|error| format!("could not list Docker networks: {error}"))?;
    ensure_success("docker network ls", &networks)?;
    let ids = String::from_utf8_lossy(&networks.stdout)
        .split_whitespace()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let mut used = Vec::new();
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
        ensure_success("docker network inspect", &output)?;
        used = String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect();
    }

    for third_octet in 0..=255 {
        let candidate = format!("10.241.{third_octet}.0/24");
        if used
            .iter()
            .all(|network| !networks_overlap(&candidate, network))
        {
            return Ok(candidate);
        }
    }
    Err("no unused subnet remains in 10.241.0.0/16".into())
}

fn config() -> Result<TestConfig, String> {
    let proxy_port = free_port()?;
    let agent_port = free_port()?;
    let central_port = free_port()?;
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let project = format!("fieldwork-it-{pid}-{nanos:x}");
    let test_subnet = match env::var("FIELDWORK_TEST_SUBNET") {
        Ok(subnet) => subnet,
        Err(_) => available_test_subnet()?,
    };
    Ok(TestConfig {
        project,
        agent_url: format!("http://127.0.0.1:{agent_port}"),
        proxy_admin_url: format!("http://127.0.0.1:{proxy_port}"),
        central_url: format!("http://127.0.0.1:{central_port}"),
        test_subnet,
        superadmin_token: "integration-central-superadmin-secret-32chars".into(),
        agent_token: "integration-agent-1".into(),
        demo_email: "operator@fieldwork.local".into(),
        demo_password: "local-demo-only".into(),
    })
}

fn compose(config: &TestConfig, args: &[&str], check: bool) -> Result<Output, String> {
    let output = Command::new("docker")
        .args([
            "compose",
            "-f",
            "compose.yml",
            "-f",
            "compose.integration.yml",
            "--profile",
            "faults",
            "-p",
            &config.project,
        ])
        .args(args)
        .current_dir(env!("CARGO_MANIFEST_DIR").trim_end_matches("/integration-tests"))
        .env(
            "FIELDWORK_TEST_PROXY_PORT",
            config.proxy_admin_url.rsplit(':').next().unwrap_or("0"),
        )
        .env(
            "FIELDWORK_TEST_AGENT_PORT",
            config.agent_url.rsplit(':').next().unwrap_or("0"),
        )
        .env(
            "FIELDWORK_TEST_CENTRAL_PORT",
            config.central_url.rsplit(':').next().unwrap_or("0"),
        )
        .env("FIELDWORK_TEST_SUBNET", &config.test_subnet)
        .env(
            "FIELDWORK_CENTRAL_SUPERADMIN_TOKEN",
            &config.superadmin_token,
        )
        .env("FIELDWORK_AGENT_TOKEN_BRANCH_1", &config.agent_token)
        .env("FIELDWORK_DEMO_EMAIL", &config.demo_email)
        .env("FIELDWORK_DEMO_PASSWORD", &config.demo_password)
        .env("FIELDWORK_DEMO_NOTIFICATION", "false")
        .output()
        .map_err(|error| format!("could not run docker compose: {error}"))?;
    if check {
        ensure_success("docker compose", &output)?;
        Ok(output)
    } else {
        Ok(output)
    }
}

fn ensure_success(command: &str, output: &Output) -> Result<(), String> {
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "{command} failed:\n{}",
            String::from_utf8_lossy(&output.stdout)
        ))
    }
}

async fn request(
    client: &Client,
    url: &str,
    method: Method,
    body: Option<Value>,
    cookie: Option<&str>,
    extra_headers: &[(&str, &str)],
) -> Result<(StatusCode, Value, Option<String>), String> {
    let mut request = client.request(method.clone(), url);
    if let Some(body) = body {
        request = request.json(&body);
    }
    if let Some(cookie) = cookie {
        request = request.header(header::COOKIE, cookie);
    }
    for (name, value) in extra_headers {
        request = request.header(*name, *value);
    }
    let response = request
        .timeout(Duration::from_secs(5))
        .send()
        .await
        .map_err(|error| format!("{method} {url}: {error}"))?;
    let status = response.status();
    let set_cookie = response
        .headers()
        .get(header::SET_COOKIE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let text = response
        .text()
        .await
        .map_err(|error| format!("could not read {url} response: {error}"))?;
    let value = serde_json::from_str(&text).unwrap_or(Value::String(text));
    if !status.is_success() {
        return Err(format!("{method} {url}: HTTP {status}: {value}"));
    }
    Ok((status, value, set_cookie))
}

async fn wait_until<F, Fut>(
    description: &str,
    timeout: Duration,
    mut predicate: F,
) -> Result<(), String>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<bool, String>>,
{
    let deadline = Instant::now() + timeout;
    let mut last_error = None;
    while Instant::now() < deadline {
        match predicate().await {
            Ok(true) => return Ok(()),
            Ok(false) => {}
            Err(error) => last_error = Some(error),
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    Err(format!(
        "timed out waiting for {description}: {}",
        last_error.unwrap_or_else(|| "condition not met".into())
    ))
}

async fn login(client: &Client, config: &TestConfig) -> Result<String, String> {
    let (_, _, set_cookie) = request(
        client,
        &format!("{}/api/v1/auth/login", config.agent_url),
        Method::POST,
        Some(json!({
            "login": config.demo_email,
            "password": config.demo_password
        })),
        None,
        &[],
    )
    .await?;
    set_cookie
        .and_then(|cookie| cookie.split(';').next().map(str::to_owned))
        .ok_or_else(|| "agent login did not return a session cookie".into())
}

async fn verify_mcp_oauth_read_only(
    config: &TestConfig,
    cookie: &str,
    expected_order_id: &str,
) -> Result<(), String> {
    let oauth_client = Client::builder()
        .redirect(Policy::none())
        .build()
        .map_err(|error| error.to_string())?;
    let base = &config.agent_url;
    let metadata = oauth_client
        .get(format!(
            "{base}/.well-known/oauth-authorization-server/agent/branch-1"
        ))
        .send()
        .await
        .map_err(|error| format!("MCP OAuth metadata request failed: {error}"))?;
    if !metadata.status().is_success() {
        return Err(format!("MCP OAuth metadata returned {}", metadata.status()));
    }
    let protected_resource = oauth_client
        .get(format!(
            "{base}/.well-known/oauth-protected-resource/agent/branch-1/api/mcp"
        ))
        .send()
        .await
        .map_err(|error| format!("MCP protected-resource metadata request failed: {error}"))?;
    if !protected_resource.status().is_success() {
        return Err(format!(
            "MCP protected-resource metadata returned {}",
            protected_resource.status()
        ));
    }

    let registration = oauth_client
        .post(format!("{base}/api/oauth/register"))
        .json(&json!({
            "client_name": "Fieldwork integration MCP client",
            "redirect_uris": ["http://127.0.0.1:39141/oauth/callback"],
            "token_endpoint_auth_method": "none"
        }))
        .send()
        .await
        .map_err(|error| format!("MCP OAuth registration failed: {error}"))?;
    if registration.status() != StatusCode::CREATED {
        return Err(format!(
            "MCP OAuth registration returned {}",
            registration.status()
        ));
    }
    let registered: Value = registration
        .json()
        .await
        .map_err(|error| format!("invalid MCP registration response: {error}"))?;
    let client_id = registered["client_id"]
        .as_str()
        .ok_or("MCP registration response has no client_id")?;

    let verifier = "fieldwork-integration-verifier-0123456789-abcdefghijk";
    use base64::Engine;
    let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .encode(sha2::Sha256::digest(verifier.as_bytes()));
    let mut authorize_url = url::Url::parse(&format!("{base}/api/oauth/authorize"))
        .map_err(|error| format!("invalid OAuth URL: {error}"))?;
    authorize_url
        .query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", "http://127.0.0.1:39141/oauth/callback")
        .append_pair("response_type", "code")
        .append_pair("scope", "work_orders:read")
        .append_pair("state", "integration-state")
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256");
    let authorization = oauth_client
        .get(authorize_url)
        .header(header::COOKIE, cookie)
        .send()
        .await
        .map_err(|error| format!("MCP authorization request failed: {error}"))?;
    if !authorization.status().is_redirection() {
        return Err(format!(
            "MCP authorization returned {}",
            authorization.status()
        ));
    }
    let consent_location = authorization
        .headers()
        .get(header::LOCATION)
        .and_then(|value| value.to_str().ok())
        .ok_or("MCP authorization did not redirect to consent")?;
    let consent_url = url::Url::parse(&format!("{base}{consent_location}"))
        .map_err(|error| format!("invalid MCP consent URL: {error}"))?;
    let consent_query = consent_url
        .query_pairs()
        .into_owned()
        .collect::<std::collections::HashMap<_, _>>();
    let request_id = consent_query
        .get("request_id")
        .ok_or("consent URL has no request_id")?;
    let csrf = consent_query.get("csrf").ok_or("consent URL has no csrf")?;
    let details = oauth_client
        .get(format!(
            "{base}/api/oauth/authorize/details?request_id={request_id}&csrf={csrf}"
        ))
        .header(header::COOKIE, cookie)
        .send()
        .await
        .map_err(|error| format!("MCP consent details failed: {error}"))?;
    if !details.status().is_success() {
        return Err(format!("MCP consent details returned {}", details.status()));
    }
    let decision = oauth_client
        .post(format!("{base}/api/oauth/authorize/decision"))
        .header(header::COOKIE, cookie)
        .form(&[
            ("request_id", request_id.as_str()),
            ("csrf", csrf.as_str()),
            ("decision", "approve"),
        ])
        .send()
        .await
        .map_err(|error| format!("MCP consent submission failed: {error}"))?;
    let callback = decision
        .headers()
        .get(header::LOCATION)
        .and_then(|value| value.to_str().ok())
        .ok_or("MCP consent did not redirect to the callback")?;
    let callback_url = url::Url::parse(callback)
        .map_err(|error| format!("invalid OAuth callback URL: {error}"))?;
    let callback_query = callback_url
        .query_pairs()
        .into_owned()
        .collect::<std::collections::HashMap<_, _>>();
    if callback_query.get("state").map(String::as_str) != Some("integration-state") {
        return Err("MCP OAuth state did not round-trip".into());
    }
    let code = callback_query
        .get("code")
        .ok_or("MCP OAuth callback has no code")?;
    let tokens = oauth_client
        .post(format!("{base}/api/oauth/token"))
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", code.as_str()),
            ("client_id", client_id),
            ("redirect_uri", "http://127.0.0.1:39141/oauth/callback"),
            ("code_verifier", verifier),
        ])
        .send()
        .await
        .map_err(|error| format!("MCP token exchange failed: {error}"))?;
    if !tokens.status().is_success() {
        return Err(format!("MCP token exchange returned {}", tokens.status()));
    }
    let token_response: Value = tokens
        .json()
        .await
        .map_err(|error| format!("invalid MCP token response: {error}"))?;
    let access_token = token_response["access_token"]
        .as_str()
        .ok_or("MCP token response has no access_token")?;
    let refresh_token = token_response["refresh_token"]
        .as_str()
        .ok_or("MCP token response has no refresh_token")?;

    let mcp_response = oauth_client
        .post(format!("{base}/api/mcp"))
        .header(header::AUTHORIZATION, format!("Bearer {access_token}"))
        .json(&json!({"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}))
        .send()
        .await
        .map_err(|error| format!("authenticated MCP tools/list failed: {error}"))?;
    if !mcp_response.status().is_success() {
        return Err(format!(
            "authenticated MCP request returned {}",
            mcp_response.status()
        ));
    }
    let tools: Value = mcp_response
        .json()
        .await
        .map_err(|error| format!("invalid MCP tools/list response: {error}"))?;
    let tool_names = tools
        .pointer("/result/tools")
        .and_then(Value::as_array)
        .ok_or("MCP tools/list omitted tools")?
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect::<Vec<_>>();
    if tool_names != ["search_work_orders", "get_work_order", "sync_overview"] {
        return Err(format!("MCP exposed unexpected tools: {tool_names:?}"));
    }
    let read_result = oauth_client
        .post(format!("{base}/api/mcp"))
        .header(header::AUTHORIZATION, format!("Bearer {access_token}"))
        .json(&json!({
            "jsonrpc":"2.0","id":2,"method":"tools/call",
            "params":{"name":"get_work_order","arguments":{"id":expected_order_id}}
        }))
        .send()
        .await
        .map_err(|error| format!("MCP read tool failed: {error}"))?;
    let result: Value = read_result
        .json()
        .await
        .map_err(|error| format!("invalid MCP tool response: {error}"))?;
    if !result.to_string().contains(expected_order_id) {
        return Err("MCP read tool did not return the authorized branch work order".into());
    }

    let refreshed = oauth_client
        .post(format!("{base}/api/oauth/token"))
        .form(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("client_id", client_id),
        ])
        .send()
        .await
        .map_err(|error| format!("MCP refresh failed: {error}"))?;
    if !refreshed.status().is_success() {
        return Err(format!("MCP refresh returned {}", refreshed.status()));
    }
    let refreshed_tokens: Value = refreshed
        .json()
        .await
        .map_err(|error| format!("invalid MCP refresh response: {error}"))?;
    let rotated_refresh = refreshed_tokens["refresh_token"]
        .as_str()
        .ok_or("MCP refresh response has no rotated refresh token")?;
    let revoked = oauth_client
        .post(format!("{base}/api/oauth/revoke"))
        .form(&[("token", rotated_refresh)])
        .send()
        .await
        .map_err(|error| format!("MCP revocation failed: {error}"))?;
    if revoked.status() != StatusCode::NO_CONTENT {
        return Err(format!("MCP revocation returned {}", revoked.status()));
    }
    let revoked_request = oauth_client
        .post(format!("{base}/api/mcp"))
        .header(
            header::AUTHORIZATION,
            format!(
                "Bearer {}",
                refreshed_tokens["access_token"]
                    .as_str()
                    .unwrap_or_default()
            ),
        )
        .json(&json!({"jsonrpc":"2.0","id":3,"method":"ping"}))
        .send()
        .await
        .map_err(|error| format!("revoked MCP token check failed: {error}"))?;
    if revoked_request.status() != StatusCode::UNAUTHORIZED {
        return Err("revocation did not invalidate the MCP access token".into());
    }
    Ok(())
}

async fn work_order(
    client: &Client,
    config: &TestConfig,
    cookie: &str,
    order_id: &str,
) -> Result<Option<String>, String> {
    let (_, orders, _) = request(
        client,
        &format!("{}/api/v1/work-orders", config.agent_url),
        Method::GET,
        None,
        Some(cookie),
        &[],
    )
    .await?;
    Ok(orders
        .as_array()
        .and_then(|orders| orders.iter().find(|row| row["id"] == order_id))
        .and_then(|row| row["sync_status"].as_str())
        .map(str::to_owned))
}

async fn inventory_item(
    client: &Client,
    config: &TestConfig,
    cookie: &str,
    item_id: &str,
) -> Result<Option<Value>, String> {
    let (_, rows, _) = request(
        client,
        &format!("{}/api/v1/inventory", config.agent_url),
        Method::GET,
        None,
        Some(cookie),
        &[],
    )
    .await?;
    Ok(rows
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["id"] == item_id))
        .cloned())
}

fn central_work_order_counts(config: &TestConfig, order_id: &str) -> Result<(i64, i64), String> {
    let sql = format!(
        "SELECT (SELECT COUNT(*) FROM work_orders WHERE id = '{order_id}'), \
         (SELECT COUNT(*) FROM received_operations WHERE payload->>'work_order_id' = '{order_id}');"
    );
    let output = compose(
        config,
        &[
            "exec",
            "-T",
            "postgres",
            "psql",
            "-U",
            "fieldwork",
            "-d",
            "fieldwork",
            "-At",
            "-c",
            &sql,
        ],
        true,
    )?;
    let output = String::from_utf8_lossy(&output.stdout);
    let (orders, receipts) = output
        .trim()
        .split_once('|')
        .ok_or_else(|| format!("unexpected central count result: {output}"))?;
    Ok((
        orders
            .parse()
            .map_err(|error| format!("invalid order count: {error}"))?,
        receipts
            .parse()
            .map_err(|error| format!("invalid receipt count: {error}"))?,
    ))
}

fn central_inventory_receipt(
    config: &TestConfig,
    consumption_id: &str,
    item_id: &str,
) -> Result<(i64, String), String> {
    let sql = format!(
        "SELECT (SELECT COUNT(*) FROM inventory_consumptions WHERE id = '{consumption_id}'), \
         (SELECT detail FROM received_operations \
          WHERE payload->>'consumption_id' = '{consumption_id}' \
            AND payload->>'item_id' = '{item_id}');"
    );
    let output = compose(
        config,
        &[
            "exec",
            "-T",
            "postgres",
            "psql",
            "-U",
            "fieldwork",
            "-d",
            "fieldwork",
            "-At",
            "-c",
            &sql,
        ],
        true,
    )?;
    let output = String::from_utf8_lossy(&output.stdout);
    let (count, detail) = output
        .trim()
        .split_once('|')
        .ok_or_else(|| format!("unexpected inventory receipt result: {output}"))?;
    Ok((
        count
            .parse()
            .map_err(|error| format!("invalid inventory consumption count: {error}"))?,
        detail.to_owned(),
    ))
}

async fn run_scenario(config: &TestConfig, client: &Client) -> Result<(), String> {
    println!("Starting isolated Compose project {}...", config.project);
    compose(
        config,
        &[
            "run",
            "--rm",
            "--no-deps",
            "central",
            "cargo",
            "build",
            "--workspace",
        ],
        true,
    )?;
    compose(
        config,
        &["up", "--build", "-d", "postgres", "central", "toxiproxy"],
        true,
    )?;
    wait_until(
        "configured Toxiproxy central proxy",
        Duration::from_secs(60),
        || async {
            request(
                client,
                &format!("{}/proxies/central", config.proxy_admin_url),
                Method::GET,
                None,
                None,
                &[],
            )
            .await
            .map(|(_, proxy, _)| proxy["name"] == "central")
        },
    )
    .await?;
    request(
        client,
        &format!("{}/proxies/central/toxics", config.proxy_admin_url),
        Method::POST,
        Some(json!({
            "name": "drop-receipt",
            "type": "limit_data",
            "stream": "downstream",
            "toxicity": 1.0,
            "attributes": {"bytes": 0}
        })),
        None,
        &[],
    )
    .await?;
    compose(config, &["up", "--build", "-d", "agent-1"], true)?;
    wait_until("branch agent health", Duration::from_secs(300), || async {
        request(
            client,
            &format!("{}/health", config.agent_url),
            Method::GET,
            None,
            None,
            &[],
        )
        .await
        .map(|_| true)
    })
    .await?;

    let mut cookie = login(client, config).await?;
    let (_, created, _) = request(
        client,
        &format!("{}/api/v1/work-orders", config.agent_url),
        Method::POST,
        Some(json!({"description": format!("Response-loss integration test {}", config.project)})),
        Some(&cookie),
        &[],
    )
    .await?;
    let order_id = created["id"]
        .as_str()
        .ok_or("work order response is missing id")?
        .to_owned();
    wait_until(
        "central commit while receipt is blocked",
        Duration::from_secs(60),
        || async { central_work_order_counts(config, &order_id).map(|counts| counts == (1, 1)) },
    )
    .await?;
    println!("Central committed one operation; its response is blocked by Toxiproxy.");
    verify_mcp_oauth_read_only(config, &cookie, &order_id).await?;
    println!(
        "PASS: MCP OAuth PKCE consent, read-only tools, refresh rotation, and revocation work per branch."
    );
    if work_order(client, config, &cookie, &order_id)
        .await?
        .as_deref()
        != Some("pending")
    {
        return Err("agent confirmed an operation whose receipt should have been dropped".into());
    }

    compose(config, &["restart", "agent-1"], true)?;
    wait_until("agent restart", Duration::from_secs(60), || async {
        request(
            client,
            &format!("{}/health", config.agent_url),
            Method::GET,
            None,
            None,
            &[],
        )
        .await
        .map(|_| true)
    })
    .await?;
    cookie = login(client, config).await?;
    if work_order(client, config, &cookie, &order_id)
        .await?
        .as_deref()
        != Some("pending")
    {
        return Err("agent restart did not preserve the pending outbox operation".into());
    }
    request(
        client,
        &format!(
            "{}/proxies/central/toxics/drop-receipt",
            config.proxy_admin_url
        ),
        Method::DELETE,
        None,
        None,
        &[],
    )
    .await?;
    request(
        client,
        &format!("{}/api/v1/sync", config.agent_url),
        Method::POST,
        None,
        Some(&cookie),
        &[],
    )
    .await?;
    wait_until(
        "local confirmation after retry",
        Duration::from_secs(60),
        || async {
            work_order(client, config, &cookie, &order_id)
                .await
                .map(|status| status.as_deref() == Some("confirmed"))
        },
    )
    .await?;
    if central_work_order_counts(config, &order_id)? != (1, 1) {
        return Err("retry caused more than one central work-order effect".into());
    }
    println!(
        "PASS: agent restart preserved the outbox; retry confirmed exactly one central effect."
    );

    let ai_unavailable = client
        .post(format!("{}/api/v1/ai/sync-insight", config.agent_url))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .map_err(|error| format!("optional AI guidance request failed: {error}"))?;
    if ai_unavailable.status() != StatusCode::SERVICE_UNAVAILABLE {
        return Err(format!(
            "AI guidance without configured provider keys returned {}",
            ai_unavailable.status()
        ));
    }
    println!(
        "PASS: optional AI guidance fails closed when provider keys are absent and does not block sync."
    );

    let agent_header = [("x-fieldwork-agent-token", config.agent_token.as_str())];
    let (_, sequence_info, _) = request(
        client,
        &format!("{}/api/v1/sync/sequence", config.central_url),
        Method::GET,
        None,
        None,
        &agent_header,
    )
    .await?;
    let scoped_branches = request(
        client,
        &format!("{}/api/v1/admin/branches", config.central_url),
        Method::GET,
        None,
        None,
        &agent_header,
    )
    .await?
    .1;
    if scoped_branches
        .as_array()
        .is_none_or(|branches| branches.len() != 1 || branches[0]["id"] != "branch-1")
    {
        return Err(format!(
            "branch credential returned out-of-scope branch settings: {scoped_branches}"
        ));
    }
    let forbidden_update = client
        .put(format!("{}/api/v1/admin/branches", config.central_url))
        .header("x-fieldwork-agent-token", &config.agent_token)
        .json(&json!([{
            "id": "branch-2",
            "name": "Out of scope",
            "city": "Nowhere",
            "code": "OUT",
            "enabled": true,
            "sort_order": 99
        }]))
        .send()
        .await
        .map_err(|error| format!("cross-branch settings request failed: {error}"))?;
    if forbidden_update.status() != StatusCode::FORBIDDEN {
        return Err(format!(
            "branch credential cross-branch settings update returned {}",
            forbidden_update.status()
        ));
    }
    let denied_inventory = client
        .get(format!(
            "{}/api/v1/admin/inventory/items",
            config.central_url
        ))
        .header("x-fieldwork-agent-token", &config.agent_token)
        .send()
        .await
        .map_err(|error| format!("agent inventory authorization request failed: {error}"))?;
    if denied_inventory.status() != StatusCode::UNAUTHORIZED {
        return Err(format!(
            "branch credential accessed central inventory administration: {}",
            denied_inventory.status()
        ));
    }
    println!(
        "PASS: branch credentials are restricted to their own settings and cannot access central inventory administration."
    );
    let collided_sequence = sequence_info["next_sequence"]
        .as_i64()
        .ok_or("central did not return its next operation sequence")?;
    let mut external_writers = tokio::task::JoinSet::new();
    for writer in 0..8 {
        let client = client.clone();
        let url = format!("{}/api/v1/sync/operations", config.central_url);
        let agent_token = config.agent_token.clone();
        let operation_id = Uuid::new_v4();
        let work_order_id = Uuid::new_v4();
        external_writers.spawn(async move {
            let response = client
                .post(url)
                .header("x-fieldwork-agent-token", agent_token)
                .json(&json!({
                    "operation_id": operation_id,
                    "branch_id": "branch-1",
                    "sequence": collided_sequence,
                    "operation_type": "work_order.created",
                    "payload": {
                        "work_order_id": work_order_id,
                        "description": format!("Simultaneous inbox writer {writer}")
                    }
                }))
                .send()
                .await
                .map_err(|error| error.to_string())?;
            Ok::<_, String>((work_order_id.to_string(), response.status()))
        });
    }
    let mut external_order_ids = Vec::new();
    let mut accepted_external_order = None;
    let mut sequence_conflicts = 0;
    while let Some(joined) = external_writers.join_next().await {
        let (work_order_id, status) =
            joined.map_err(|error| format!("central writer task failed: {error}"))??;
        external_order_ids.push(work_order_id.clone());
        if status.is_success() {
            if accepted_external_order.replace(work_order_id).is_some() {
                return Err("multiple simultaneous operations accepted one sequence".into());
            }
        } else if status == StatusCode::CONFLICT {
            sequence_conflicts += 1;
        } else {
            return Err(format!(
                "simultaneous inbox writer returned unexpected {status}"
            ));
        }
    }
    if accepted_external_order.is_none() || sequence_conflicts != 7 {
        return Err(format!(
            "expected one accepted operation and seven sequence conflicts; got {} accepted and {sequence_conflicts} conflicts",
            usize::from(accepted_external_order.is_some())
        ));
    }
    for order_id in &external_order_ids {
        let expected = if accepted_external_order.as_ref() == Some(order_id) {
            (1, 1)
        } else {
            (0, 0)
        };
        if central_work_order_counts(config, order_id)? != expected {
            return Err(format!(
                "simultaneous inbox writer {order_id} did not have expected effect count {expected:?}"
            ));
        }
    }

    request(
        client,
        &format!("{}/proxies/central/toxics", config.proxy_admin_url),
        Method::POST,
        Some(json!({
            "name": "hold-sequence-collision",
            "type": "limit_data",
            "stream": "upstream",
            "toxicity": 1.0,
            "attributes": {"bytes": 0}
        })),
        None,
        &[],
    )
    .await?;
    let mut local_writers = tokio::task::JoinSet::new();
    for description in [
        "First queued operation after sequence collision",
        "Second queued operation after sequence collision",
    ] {
        let client = client.clone();
        let url = format!("{}/api/v1/work-orders", config.agent_url);
        let cookie = cookie.clone();
        let description = description.to_owned();
        local_writers.spawn(async move {
            let (_, created, _) = request(
                &client,
                &url,
                Method::POST,
                Some(json!({"description": description})),
                Some(&cookie),
                &[],
            )
            .await?;
            created["id"]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| "queued work order response is missing id".to_owned())
        });
    }
    let mut queued_ids = Vec::new();
    while let Some(joined) = local_writers.join_next().await {
        queued_ids.push(joined.map_err(|error| format!("local writer task failed: {error}"))??);
    }
    if queued_ids.len() != 2 || queued_ids[0] == queued_ids[1] {
        return Err("simultaneous local writers did not create distinct work orders".into());
    }
    request(
        client,
        &format!(
            "{}/proxies/central/toxics/hold-sequence-collision",
            config.proxy_admin_url
        ),
        Method::DELETE,
        None,
        None,
        &[],
    )
    .await?;
    wait_until(
        "colliding and subsequent local operations to be re-sequenced and confirmed",
        Duration::from_secs(90),
        || async {
            for queued_id in &queued_ids {
                if work_order(client, config, &cookie, queued_id)
                    .await?
                    .as_deref()
                    != Some("confirmed")
                {
                    return Ok(false);
                }
            }
            Ok(true)
        },
    )
    .await?;
    if queued_ids
        .iter()
        .any(|order_id| central_work_order_counts(config, order_id).ok() != Some((1, 1)))
    {
        return Err("sequence recovery lost or duplicated a work-order effect".into());
    }
    println!(
        "PASS: eight simultaneous central writers serialized a colliding sequence; two simultaneous local writers were re-sequenced and confirmed exactly once."
    );

    let admin_header = [(
        "x-fieldwork-superadmin-token",
        config.superadmin_token.as_str(),
    )];
    let (_, item, _) = request(
        client,
        &format!("{}/api/v1/admin/inventory/items", config.central_url),
        Method::POST,
        Some(json!({"name":"Integration filter", "unit":"units"})),
        None,
        &admin_header,
    )
    .await?;
    let item_id = item["id"]
        .as_str()
        .ok_or("inventory item response is missing id")?
        .to_owned();
    request(
        client,
        &format!("{}/api/v1/admin/inventory/quotas", config.central_url),
        Method::PUT,
        Some(json!({"branch_id":"branch-1", "item_id":item_id, "quota":5})),
        None,
        &admin_header,
    )
    .await?;
    wait_until(
        "initial branch inventory snapshot",
        Duration::from_secs(60),
        || async {
            inventory_item(client, config, &cookie, &item_id)
                .await
                .map(|item| item.is_some())
        },
    )
    .await?;

    request(
        client,
        &format!("{}/proxies/central/toxics", config.proxy_admin_url),
        Method::POST,
        Some(json!({
            "name":"block-inventory-request",
            "type":"limit_data",
            "stream":"upstream",
            "toxicity":1.0,
            "attributes":{"bytes":0}
        })),
        None,
        &[],
    )
    .await?;
    let (_, consumption, _) = request(
        client,
        &format!("{}/api/v1/inventory", config.agent_url),
        Method::POST,
        Some(json!({"item_id":item_id, "quantity":4})),
        Some(&cookie),
        &[],
    )
    .await?;
    let consumption_id = consumption["id"]
        .as_str()
        .ok_or("consumption response is missing id")?
        .to_owned();

    compose(config, &["restart", "agent-1"], true)?;
    wait_until(
        "agent restart during offline stock consumption",
        Duration::from_secs(60),
        || async {
            request(
                client,
                &format!("{}/health", config.agent_url),
                Method::GET,
                None,
                None,
                &[],
            )
            .await
            .map(|_| true)
        },
    )
    .await?;
    cookie = login(client, config).await?;
    let offline_item = inventory_item(client, config, &cookie, &item_id)
        .await?
        .ok_or("offline inventory snapshot disappeared after restart")?;
    if offline_item["pending"] != 4 || offline_item["available"] != 1 {
        return Err(format!(
            "offline inventory state was not preserved: {offline_item}"
        ));
    }
    request(
        client,
        &format!("{}/api/v1/admin/inventory/quotas", config.central_url),
        Method::PUT,
        Some(json!({"branch_id":"branch-1", "item_id":item_id, "quota":2})),
        None,
        &admin_header,
    )
    .await?;
    request(
        client,
        &format!(
            "{}/proxies/central/toxics/block-inventory-request",
            config.proxy_admin_url
        ),
        Method::DELETE,
        None,
        None,
        &[],
    )
    .await?;
    request(
        client,
        &format!("{}/api/v1/sync", config.agent_url),
        Method::POST,
        None,
        Some(&cookie),
        &[],
    )
    .await?;
    wait_until(
        "offline stock consumption sync and over-quota report",
        Duration::from_secs(60),
        || async {
            inventory_item(client, config, &cookie, &item_id)
                .await
                .map(|item| {
                    item.is_some_and(|item| item["over_quota"] == true && item["pending"] == 0)
                })
        },
    )
    .await?;
    if central_inventory_receipt(config, &consumption_id, &item_id)?
        != (1, "applied_over_quota".to_owned())
    {
        return Err("offline consumption was not recorded once as over quota".into());
    }
    println!(
        "PASS: offline stock consumption survived restart and quota reduction, then synced as over quota."
    );
    Ok(())
}

#[tokio::main]
async fn main() {
    let result = async {
        let config = config()?;
        let client = Client::new();
        let result = run_scenario(&config, &client).await;
        if let Err(error) = &result {
            eprintln!("{error}");
            if let Ok(logs) = compose(
                &config,
                &[
                    "logs",
                    "--tail=100",
                    "postgres",
                    "central",
                    "toxiproxy",
                    "agent-1",
                ],
                false,
            ) {
                eprintln!("{}", String::from_utf8_lossy(&logs.stdout));
            }
        }
        let cleanup = compose(&config, &["down", "--volumes", "--remove-orphans"], false)?;
        if !cleanup.status.success() {
            return Err(format!(
                "could not clean up isolated integration Compose project:\n{}",
                String::from_utf8_lossy(&cleanup.stdout)
            ));
        }
        result
    }
    .await;
    if let Err(error) = result {
        eprintln!("integration test failed: {error}");
        std::process::exit(1);
    }
}
