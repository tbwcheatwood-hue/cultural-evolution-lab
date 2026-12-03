use eventsource_stream::Eventsource;
use futures_util::StreamExt;
use reqwest::Client;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::sync::{Mutex, RwLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    LmStudio,
    Ollama,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LlmLane {
    Chronicler,
    Mutator,
    Elder,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LaneConfig {
    pub enabled: bool,
    pub provider: Provider,
    pub model: String,
    pub temperature: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmConfig {
    pub lm_studio_url: String,
    pub ollama_url: String,
    pub serialize_requests: bool,
    pub auto_chronicle: bool,
    pub chronicler: LaneConfig,
    pub mutator: LaneConfig,
    pub elder: LaneConfig,
}

impl Default for LlmConfig {
    fn default() -> Self {
        Self {
            lm_studio_url: "http://127.0.0.1:1234/v1".into(),
            ollama_url: "http://127.0.0.1:11434/v1".into(),
            serialize_requests: true,
            auto_chronicle: false,
            chronicler: LaneConfig {
                enabled: true,
                provider: Provider::LmStudio,
                model: String::new(),
                temperature: 0.75,
            },
            mutator: LaneConfig {
                enabled: false,
                provider: Provider::Ollama,
                model: String::new(),
                temperature: 0.4,
            },
            elder: LaneConfig {
                enabled: false,
                provider: Provider::Ollama,
                model: String::new(),
                temperature: 0.3,
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredModel {
    pub id: String,
    pub provider: Provider,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveryResult {
    pub lm_studio_online: bool,
    pub ollama_online: bool,
    pub models: Vec<DiscoveredModel>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamChunkEvent {
    pub lane: LlmLane,
    pub chunk: String,
    pub done: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MutatedTraitOutput {
    pub name: String,
    pub domain: String,
    pub utility_bonus: f32,
    pub proto_word: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ElderDecisionOutput {
    pub action: String,
    pub target_trait: Option<String>,
    pub rationale: String,
}

pub struct LlmRouter {
    client: Client,
    pub config: RwLock<LlmConfig>,
    vram_lock: Mutex<()>,
}

impl LlmRouter {
    pub fn new() -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(120))
            .build()
            .expect("failed to build reqwest client");

        Self {
            client,
            config: RwLock::new(LlmConfig::default()),
            vram_lock: Mutex::new(()),
        }
    }

    fn base_url(cfg: &LlmConfig, provider: Provider) -> String {
        match provider {
            Provider::LmStudio => cfg.lm_studio_url.trim_end_matches('/').to_string(),
            Provider::Ollama => cfg.ollama_url.trim_end_matches('/').to_string(),
        }
    }

    fn lane_cfg(cfg: &LlmConfig, lane: LlmLane) -> LaneConfig {
        match lane {
            LlmLane::Chronicler => cfg.chronicler.clone(),
            LlmLane::Mutator => cfg.mutator.clone(),
            LlmLane::Elder => cfg.elder.clone(),
        }
    }

    pub async fn discover(&self) -> DiscoveryResult {
        let cfg = self.config.read().await.clone();
        let (lms, oll) = tokio::join!(
            self.fetch_models(&cfg.lm_studio_url, Provider::LmStudio),
            self.fetch_models(&cfg.ollama_url, Provider::Ollama),
        );

        let mut models = Vec::new();
        let lm_studio_online = match lms {
            Ok(m) => {
                models.extend(m);
                true
            }
            Err(_) => false,
        };
        let ollama_online = match oll {
            Ok(m) => {
                models.extend(m);
                true
            }
            Err(_) => false,
        };

        DiscoveryResult {
            lm_studio_online,
            ollama_online,
            models,
        }
    }

    async fn fetch_models(
        &self,
        base_url: &str,
        provider: Provider,
    ) -> Result<Vec<DiscoveredModel>, String> {
        #[derive(Deserialize)]
        struct ModelsResp {
            data: Vec<ModelEntry>,
        }
        #[derive(Deserialize)]
        struct ModelEntry {
            id: String,
        }

        let url = format!("{}/models", base_url.trim_end_matches('/'));
        let resp = self
            .client
            .get(&url)
            .timeout(Duration::from_secs(2))
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if !resp.status().is_success() {
            return Err(format!("HTTP {}", resp.status()));
        }

        let parsed: ModelsResp = resp.json().await.map_err(|e| e.to_string())?;
        Ok(parsed
            .data
            .into_iter()
            .map(|m| DiscoveredModel { id: m.id, provider })
            .collect())
    }

    pub async fn stream_chronicler(
        &self,
        app: &AppHandle,
        system_prompt: &str,
        user_prompt: &str,
    ) -> Result<String, String> {
        let cfg = self.config.read().await.clone();
        let lane = Self::lane_cfg(&cfg, LlmLane::Chronicler);
        if !lane.enabled || lane.model.is_empty() {
            return Err("Chronicler lane is disabled or has no model selected.".into());
        }

        let _guard = if cfg.serialize_requests {
            Some(self.vram_lock.lock().await)
        } else {
            None
        };

        let url = format!("{}/chat/completions", Self::base_url(&cfg, lane.provider));
        let body = serde_json::json!({
            "model": lane.model,
            "temperature": lane.temperature,
            "stream": true,
            "messages": [
                { "role": "system", "content": system_prompt },
                { "role": "user", "content": user_prompt }
            ]
        });

        let resp = self
            .client
            .post(&url)
            .json(&body)
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if !resp.status().is_success() {
            return Err(format!("LLM HTTP {}", resp.status()));
        }

        let mut stream = resp.bytes_stream().eventsource();
        let mut full_text = String::new();

        while let Some(event) = stream.next().await {
            match event {
                Ok(ev) => {
                    if ev.data.trim() == "[DONE]" {
                        break;
                    }
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&ev.data) {
                        if let Some(delta) = v["choices"][0]["delta"]["content"].as_str() {
                            full_text.push_str(delta);
                            let _ = app.emit(
                                "llm:stream",
                                StreamChunkEvent {
                                    lane: LlmLane::Chronicler,
                                    chunk: delta.to_string(),
                                    done: false,
                                    error: None,
                                },
                            );
                        }
                    }
                }
                Err(e) => {
                    let msg = e.to_string();
                    let _ = app.emit(
                        "llm:stream",
                        StreamChunkEvent {
                            lane: LlmLane::Chronicler,
                            chunk: String::new(),
                            done: true,
                            error: Some(msg.clone()),
                        },
                    );
                    return Err(msg);
                }
            }
        }

        let _ = app.emit(
            "llm:stream",
            StreamChunkEvent {
                lane: LlmLane::Chronicler,
                chunk: String::new(),
                done: true,
                error: None,
            },
        );
        Ok(full_text)
    }

    pub async fn complete_json<T: DeserializeOwned>(
        &self,
        lane_id: LlmLane,
        system_prompt: &str,
        user_prompt: &str,
    ) -> Result<T, String> {
        let cfg = self.config.read().await.clone();
        let lane = Self::lane_cfg(&cfg, lane_id);
        if !lane.enabled || lane.model.is_empty() {
            return Err(format!("{lane_id:?} lane is disabled or has no model selected."));
        }

        let _guard = if cfg.serialize_requests {
            Some(self.vram_lock.lock().await)
        } else {
            None
        };

        let url = format!("{}/chat/completions", Self::base_url(&cfg, lane.provider));
        let mut messages = vec![
            serde_json::json!({ "role": "system", "content": system_prompt }),
            serde_json::json!({ "role": "user", "content": user_prompt }),
        ];

        for attempt in 0..2 {
            let body = serde_json::json!({
                "model": lane.model,
                "temperature": lane.temperature,
                "stream": false,
                "response_format": { "type": "json_object" },
                "messages": messages
            });

            let resp = self
                .client
                .post(&url)
                .json(&body)
                .send()
                .await
                .map_err(|e| e.to_string())?;

            if !resp.status().is_success() {
                return Err(format!("LLM HTTP {}", resp.status()));
            }

            let raw: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
            let content = raw["choices"][0]["message"]["content"]
                .as_str()
                .ok_or_else(|| "Empty LLM content".to_string())?;

            let cleaned = strip_code_fences(content);
            match serde_json::from_str::<T>(cleaned) {
                Ok(parsed) => return Ok(parsed),
                Err(err) if attempt == 0 => {
                    messages.push(serde_json::json!({ "role": "assistant", "content": content }));
                    messages.push(serde_json::json!({
                        "role": "user",
                        "content": format!("Invalid JSON ({err}). Return ONLY a valid raw JSON object matching the exact requested keys.")
                    }));
                }
                Err(err) => return Err(format!("JSON schema error after retry: {err}")),
            }
        }

        Err("Unreachable retry exhaustion".into())
    }
}

fn strip_code_fences(s: &str) -> &str {
    let trimmed = s.trim();
    if let Some(rest) = trimmed.strip_prefix("```") {
        let rest = rest.strip_prefix("json").unwrap_or(rest).trim_start();
        if let Some(inner) = rest.strip_suffix("```") {
            return inner.trim();
        }
    }
    trimmed
}
