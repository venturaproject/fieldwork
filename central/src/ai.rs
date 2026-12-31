use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::{Mutex, Semaphore};

const CIRCUIT_FAILURE_THRESHOLD: u8 = 2;
const CIRCUIT_COOLDOWN: Duration = Duration::from_secs(30);
const BRANCH_COOLDOWN: Duration = Duration::from_secs(30);
const MAX_SUMMARY_CHARS: usize = 700;

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CountBand {
    None,
    Few,
    Several,
    Many,
}

impl CountBand {
    #[cfg(test)]
    pub fn from_count(count: usize) -> Self {
        match count {
            0 => Self::None,
            1..=4 => Self::Few,
            5..=19 => Self::Several,
            _ => Self::Many,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SyncInsightInput {
    pub pending: CountBand,
    pub sending: CountBand,
    pub confirmed: CountBand,
    pub rejected: CountBand,
    pub sequence_conflicts: CountBand,
    pub authorization_errors: CountBand,
    pub unsupported_operations: CountBand,
    pub other_errors: CountBand,
}

#[derive(Debug, Clone, Serialize)]
pub struct SyncInsight {
    pub summary: String,
    pub provider: String,
    pub model: String,
}

#[derive(Debug)]
pub enum AiError {
    Unavailable,
    RateLimited,
}

#[derive(Clone)]
struct Provider {
    name: String,
    endpoint: String,
    model: String,
    api_key: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CompatibleProviderConfig {
    name: String,
    base_url: String,
    model: String,
    api_key: String,
}

#[derive(Clone)]
pub struct AiGateway {
    inner: Arc<AiGatewayInner>,
}

struct AiGatewayInner {
    client: Client,
    providers: Vec<Provider>,
    circuits: Mutex<HashMap<String, CircuitState>>,
    branch_requests: Mutex<HashMap<String, Instant>>,
    permits: Semaphore,
}

#[derive(Default)]
struct CircuitState {
    consecutive_failures: u8,
    opened_until: Option<Instant>,
    probe_in_flight: bool,
}

impl CircuitState {
    fn try_enter(&mut self, now: Instant) -> bool {
        let Some(opened_until) = self.opened_until else {
            return true;
        };
        if now < opened_until || self.probe_in_flight {
            return false;
        }
        self.probe_in_flight = true;
        true
    }

    fn record_success(&mut self) {
        self.consecutive_failures = 0;
        self.opened_until = None;
        self.probe_in_flight = false;
    }

    fn record_failure(&mut self, now: Instant) {
        let was_probe = self.probe_in_flight;
        self.probe_in_flight = false;
        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
        if was_probe || self.consecutive_failures >= CIRCUIT_FAILURE_THRESHOLD {
            self.opened_until = Some(now + CIRCUIT_COOLDOWN);
            self.consecutive_failures = 0;
        }
    }
}

#[derive(Serialize)]
struct ChatRequest<'a> {
    model: &'a str,
    messages: [ChatMessage<'a>; 2],
    max_tokens: u16,
    temperature: f32,
}

#[derive(Serialize)]
struct ChatMessage<'a> {
    role: &'a str,
    content: String,
}

#[derive(Deserialize)]
struct ChatResponse {
    model: Option<String>,
    choices: Vec<ChatChoice>,
}

#[derive(Deserialize)]
struct ChatChoice {
    message: ChatResponseMessage,
}

#[derive(Deserialize)]
struct ChatResponseMessage {
    content: Option<String>,
}

impl AiGateway {
    #[cfg(test)]
    pub fn disabled() -> Self {
        Self {
            inner: Arc::new(AiGatewayInner {
                client: Client::new(),
                providers: Vec::new(),
                circuits: Mutex::new(HashMap::new()),
                branch_requests: Mutex::new(HashMap::new()),
                permits: Semaphore::new(4),
            }),
        }
    }

    pub fn from_env() -> Result<Self, String> {
        let provider_order =
            std::env::var("AI_PROVIDER_ORDER").unwrap_or_else(|_| "groq,nvidia,freeai".into());
        let production =
            std::env::var("FIELDWORK_ENV").unwrap_or_else(|_| "production".into()) == "production";
        let compatible_json =
            std::env::var("AI_COMPATIBLE_PROVIDERS_JSON").unwrap_or_else(|_| "[]".into());
        let compatible_configs: Vec<CompatibleProviderConfig> =
            serde_json::from_str(&compatible_json)
                .map_err(|_| "AI_COMPATIBLE_PROVIDERS_JSON must be a JSON array".to_owned())?;
        let mut compatible_providers = HashMap::new();
        for config in compatible_configs {
            let provider = compatible_provider(config, production)?;
            let name = provider.name.clone();
            if compatible_providers
                .insert(name.clone(), provider)
                .is_some()
            {
                return Err(format!("duplicate compatible AI provider: {name}"));
            }
        }
        let mut providers = Vec::new();

        for name in provider_order.split(',').map(str::trim) {
            let provider = match name {
                "groq" => provider_from_env(
                    "groq",
                    "https://api.groq.com/openai/v1/chat/completions",
                    "GROQ_API_KEY",
                    "AI_GROQ_MODEL",
                    "qwen/qwen3.8-27b",
                ),
                "nvidia" => provider_from_env(
                    "nvidia",
                    "https://integrate.api.nvidia.com/v1/chat/completions",
                    "NVIDIA_API_KEY",
                    "AI_NVIDIA_MODEL",
                    "nvidia/nemotron-3.5-lightning-30b-a3b",
                ),
                "freeai" => provider_from_env(
                    "freeai",
                    "https://api.free.ai/v1/chat/completions",
                    "FREEAI_API_KEY",
                    "AI_FREEAI_MODEL",
                    "auto",
                )
                .or_else(|| {
                    provider_from_env(
                        "freeai",
                        "https://api.free.ai/v1/chat/completions",
                        "FREE_IAM_API_KEY",
                        "AI_FREEAI_MODEL",
                        "auto",
                    )
                }),
                "" => None,
                _ => match compatible_providers.remove(name) {
                    Some(provider) => Some(provider),
                    None => {
                        tracing::warn!(provider = name, "unknown AI provider in AI_PROVIDER_ORDER");
                        None
                    }
                },
            };
            if let Some(provider) = provider
                && !providers
                    .iter()
                    .any(|configured: &Provider| configured.name == provider.name)
            {
                providers.push(provider);
            }
        }

        let client = Client::builder()
            .timeout(Duration::from_secs(12))
            .build()
            .map_err(|_| "could not initialize AI HTTP client".to_owned())?;
        Ok(Self {
            inner: Arc::new(AiGatewayInner {
                client,
                providers,
                circuits: Mutex::new(HashMap::new()),
                branch_requests: Mutex::new(HashMap::new()),
                permits: Semaphore::new(4),
            }),
        })
    }

    pub async fn sync_insight(
        &self,
        branch_id: &str,
        input: &SyncInsightInput,
    ) -> Result<SyncInsight, AiError> {
        if self.inner.providers.is_empty() {
            return Err(AiError::Unavailable);
        }

        {
            let mut requests = self.inner.branch_requests.lock().await;
            let now = Instant::now();
            if requests
                .get(branch_id)
                .is_some_and(|last_request| now.duration_since(*last_request) < BRANCH_COOLDOWN)
            {
                return Err(AiError::RateLimited);
            }
            requests.insert(branch_id.to_owned(), now);
        }

        let _permit = self
            .inner
            .permits
            .try_acquire()
            .map_err(|_| AiError::RateLimited)?;

        for provider in &self.inner.providers {
            let circuit_key = format!("{}:{}", provider.name, provider.model);
            let may_attempt = self
                .inner
                .circuits
                .lock()
                .await
                .entry(circuit_key.clone())
                .or_default()
                .try_enter(Instant::now());
            if !may_attempt {
                continue;
            }

            match self.call_provider(provider, input).await {
                Some((summary, model)) => {
                    self.inner
                        .circuits
                        .lock()
                        .await
                        .entry(circuit_key)
                        .or_default()
                        .record_success();
                    return Ok(SyncInsight {
                        summary,
                        provider: provider.name.clone(),
                        model,
                    });
                }
                None => {
                    tracing::warn!(
                        provider = provider.name,
                        model = provider.model,
                        "AI provider request failed; trying the next configured provider"
                    );
                    self.inner
                        .circuits
                        .lock()
                        .await
                        .entry(circuit_key)
                        .or_default()
                        .record_failure(Instant::now());
                }
            }
        }
        Err(AiError::Unavailable)
    }

    async fn call_provider(
        &self,
        provider: &Provider,
        input: &SyncInsightInput,
    ) -> Option<(String, String)> {
        let request = ChatRequest {
            model: &provider.model,
            messages: [
                ChatMessage {
                    role: "system",
                    content: "Eres un asistente de soporte operativo. Responde en español en un máximo de tres frases. Entrega solo la respuesta final: no incluyas análisis, razonamiento interno ni pasos de pensamiento. Usa únicamente los contadores agregados y las categorías de error recibidas. No inventes detalles, identificadores, personas ni causas no demostradas. Da orientación general, no instrucciones para ejecutar cambios. Indica que una persona debe verificar la causa.".into(),
                },
                ChatMessage {
                    role: "user",
                    content: serde_json::to_string(input).ok()?,
                },
            ],
            max_tokens: 256,
            temperature: 0.1,
        };
        let response = self
            .inner
            .client
            .post(&provider.endpoint)
            .bearer_auth(&provider.api_key)
            .json(&request)
            .send()
            .await
            .ok()?;
        if !response.status().is_success() {
            tracing::warn!(
                provider = provider.name,
                status = response.status().as_u16(),
                "AI provider returned a non-success status"
            );
            return None;
        }
        let response = response.json::<ChatResponse>().await.ok()?;
        let content = response.choices.into_iter().next()?.message.content?;
        let summary = sanitize_summary(&content)?;
        Some((
            summary,
            response.model.unwrap_or_else(|| provider.model.clone()),
        ))
    }
}

fn sanitize_summary(content: &str) -> Option<String> {
    let summary = content
        .chars()
        .filter(|character| !character.is_control() || *character == '\n')
        .take(MAX_SUMMARY_CHARS)
        .collect::<String>()
        .trim()
        .to_owned();
    let normalized = summary.to_ascii_lowercase();
    let reasoning_markers = [
        "thinking process",
        "chain of thought",
        "let me think",
        "analysis:",
        "reasoning:",
        "razonamiento interno",
        "paso a paso",
    ];
    if summary.is_empty()
        || reasoning_markers
            .iter()
            .any(|marker| normalized.contains(marker))
    {
        return None;
    }
    Some(summary)
}

fn provider_from_env(
    name: &'static str,
    endpoint: &'static str,
    key_name: &str,
    model_name: &str,
    default_model: &str,
) -> Option<Provider> {
    let api_key = std::env::var(key_name)
        .ok()
        .filter(|value| !value.trim().is_empty())?;
    let model = std::env::var(model_name).unwrap_or_else(|_| default_model.into());
    Some(Provider {
        name: name.into(),
        endpoint: endpoint.into(),
        model,
        api_key,
    })
}

fn compatible_provider(
    config: CompatibleProviderConfig,
    production: bool,
) -> Result<Provider, String> {
    let name_is_valid = !config.name.is_empty()
        && config.name.len() <= 32
        && config.name.as_bytes()[0].is_ascii_lowercase()
        && config.name.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_'
        });
    if !name_is_valid
        || matches!(config.name.as_str(), "groq" | "nvidia" | "freeai")
        || config.model.trim().is_empty()
        || config.model.len() > 200
        || config.api_key.trim().is_empty()
    {
        return Err("invalid compatible AI provider configuration".into());
    }

    let mut url = reqwest::Url::parse(&config.base_url)
        .map_err(|_| "compatible AI provider base_url must be a valid URL".to_owned())?;
    let local_http = url.scheme() == "http"
        && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if (url.scheme() != "https" && !local_http)
        || url.username() != ""
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || (production && url.scheme() != "https")
    {
        return Err(
            "compatible AI providers must use HTTPS in production; URL credentials, query, and fragment are not allowed"
                .into(),
        );
    }
    if !url
        .path()
        .trim_end_matches('/')
        .ends_with("/chat/completions")
    {
        let base_path = url.path().trim_end_matches('/');
        url.set_path(&format!("{base_path}/chat/completions"));
    }

    Ok(Provider {
        name: config.name,
        endpoint: url.to_string(),
        model: config.model,
        api_key: config.api_key,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Json, Router, http::StatusCode, routing::post};
    use serde_json::{Value, json};

    #[test]
    fn count_bands_hide_exact_counts() {
        assert_eq!(CountBand::from_count(0), CountBand::None);
        assert_eq!(CountBand::from_count(1), CountBand::Few);
        assert_eq!(CountBand::from_count(4), CountBand::Few);
        assert_eq!(CountBand::from_count(5), CountBand::Several);
        assert_eq!(CountBand::from_count(19), CountBand::Several);
        assert_eq!(CountBand::from_count(20), CountBand::Many);
    }

    #[test]
    fn sync_insight_contract_rejects_free_text_fields() {
        let valid = r#"{
          "pending":"few","sending":"none","confirmed":"many","rejected":"few",
          "sequence_conflicts":"few","authorization_errors":"none",
          "unsupported_operations":"none","other_errors":"none"
        }"#;
        assert!(serde_json::from_str::<SyncInsightInput>(valid).is_ok());
        assert!(
            serde_json::from_str::<SyncInsightInput>(
                r#"{
                  "pending":"few","sending":"none","confirmed":"many","rejected":"few",
                  "sequence_conflicts":"few","authorization_errors":"none",
                  "unsupported_operations":"none","other_errors":"none",
                  "description":"customer name and work details"
                }"#
            )
            .is_err()
        );
    }

    #[test]
    fn compatible_provider_validates_and_normalizes_endpoint() {
        let provider = compatible_provider(
            CompatibleProviderConfig {
                name: "my-openai".into(),
                base_url: "https://api.example.test/v1/".into(),
                model: "example-model".into(),
                api_key: "test-secret".into(),
            },
            true,
        )
        .expect("valid production-compatible endpoint");
        assert_eq!(provider.name, "my-openai");
        assert_eq!(
            provider.endpoint,
            "https://api.example.test/v1/chat/completions"
        );

        assert!(
            compatible_provider(
                CompatibleProviderConfig {
                    name: "my-openai".into(),
                    base_url: "http://api.example.test/v1".into(),
                    model: "example-model".into(),
                    api_key: "test-secret".into(),
                },
                true,
            )
            .is_err()
        );
        assert!(
            compatible_provider(
                CompatibleProviderConfig {
                    name: "groq".into(),
                    base_url: "https://api.example.test/v1".into(),
                    model: "example-model".into(),
                    api_key: "test-secret".into(),
                },
                false,
            )
            .is_err()
        );
    }

    #[test]
    fn summary_filter_rejects_internal_reasoning_and_bounds_output() {
        assert_eq!(
            sanitize_summary("Revisa los errores y confirma la causa."),
            Some("Revisa los errores y confirma la causa.".into())
        );
        assert!(sanitize_summary("Here's a thinking process: first...").is_none());
        assert!(sanitize_summary("Razonamiento interno: ...").is_none());
        assert_eq!(
            sanitize_summary(&"a".repeat(MAX_SUMMARY_CHARS + 20))
                .expect("non-empty bounded summary")
                .chars()
                .count(),
            MAX_SUMMARY_CHARS
        );
    }

    #[test]
    fn circuit_opens_after_failures_and_allows_one_recovery_probe() {
        let now = Instant::now();
        let mut circuit = CircuitState::default();
        assert!(circuit.try_enter(now));
        circuit.record_failure(now);
        assert!(circuit.try_enter(now));
        circuit.record_failure(now);
        assert!(!circuit.try_enter(now));
        let after_cooldown = now + CIRCUIT_COOLDOWN + Duration::from_millis(1);
        assert!(circuit.try_enter(after_cooldown));
        assert!(!circuit.try_enter(after_cooldown));
        circuit.record_success();
        assert!(circuit.try_enter(after_cooldown));
    }

    #[tokio::test]
    async fn insight_falls_back_and_limits_each_branch() {
        async fn fail() -> StatusCode {
            StatusCode::SERVICE_UNAVAILABLE
        }

        async fn succeed(Json(request): Json<Value>) -> Json<Value> {
            let user_message = request["messages"][1]["content"]
                .as_str()
                .unwrap_or_default();
            let contains_only_bands =
                serde_json::from_str::<SyncInsightInput>(user_message).is_ok();
            Json(json!({
                "model": "mock-model",
                "choices": [{
                    "message": {
                        "content": if contains_only_bands {
                            "Revisa los conflictos recientes y confirma la causa."
                        } else {
                            "Entrada de prueba no válida."
                        }
                    }
                }]
            }))
        }

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock provider");
        let address = listener.local_addr().expect("mock provider address");
        let app = Router::new()
            .route("/fail", post(fail))
            .route("/success", post(succeed));
        tokio::spawn(async move {
            axum::serve(listener, app)
                .await
                .expect("mock provider server");
        });

        let gateway = AiGateway {
            inner: Arc::new(AiGatewayInner {
                client: Client::new(),
                providers: vec![
                    Provider {
                        name: "primary".into(),
                        endpoint: format!("http://{address}/fail"),
                        model: "primary-model".into(),
                        api_key: "test-key".into(),
                    },
                    Provider {
                        name: "fallback".into(),
                        endpoint: format!("http://{address}/success"),
                        model: "fallback-model".into(),
                        api_key: "test-key".into(),
                    },
                ],
                circuits: Mutex::new(HashMap::new()),
                branch_requests: Mutex::new(HashMap::new()),
                permits: Semaphore::new(1),
            }),
        };
        let input = SyncInsightInput {
            pending: CountBand::Few,
            sending: CountBand::None,
            confirmed: CountBand::Many,
            rejected: CountBand::Few,
            sequence_conflicts: CountBand::Few,
            authorization_errors: CountBand::None,
            unsupported_operations: CountBand::None,
            other_errors: CountBand::None,
        };
        let insight = gateway
            .sync_insight("branch-1", &input)
            .await
            .expect("fallback provider returns guidance");
        assert_eq!(insight.provider, "fallback");
        assert_eq!(insight.model, "mock-model");
        assert!(insight.summary.contains("conflictos"));
        assert!(matches!(
            gateway.sync_insight("branch-1", &input).await,
            Err(AiError::RateLimited)
        ));
    }
}
