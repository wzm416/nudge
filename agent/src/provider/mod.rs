//! Pluggable ModelProvider: OpenAI / OpenAI-compatible / Anthropic / Ollama + fallbacks.

mod anthropic;
mod heuristic;
mod ollama;
mod openai;

use anyhow::{anyhow, Result};
use async_trait::async_trait;
use serde_json::Value;
use tracing::{info, warn};

use crate::config::Config;
use crate::types::{RememberIntentProposal, SinkChoice};

pub use anthropic::AnthropicProvider;
pub use heuristic::HeuristicProvider;
pub use ollama::OllamaProvider;
pub use openai::{OpenAiCompatibleProvider, OpenAiProvider};

#[async_trait]
pub trait ModelProvider: Send + Sync {
    fn name(&self) -> &str;
    async fn classify_remember_intent(
        &self,
        message: &str,
        chat_name: &str,
        memory_hints: &[String],
    ) -> Result<RememberIntentProposal>;
}

pub struct FallbackChain {
    providers: Vec<Box<dyn ModelProvider>>,
}

impl FallbackChain {
    pub fn from_config(cfg: &Config) -> Self {
        let mut providers: Vec<Box<dyn ModelProvider>> = Vec::new();
        for name in &cfg.provider_order {
            match name.as_str() {
                "openai" => {
                    if let Some(key) = &cfg.openai_api_key {
                        providers.push(Box::new(OpenAiProvider::new(
                            key.clone(),
                            cfg.openai_model.clone(),
                        )));
                    }
                }
                "openai_compat" | "openai-compatible" | "compatible" => {
                    if let (Some(base), Some(model)) =
                        (&cfg.openai_compat_base_url, &cfg.openai_compat_model)
                    {
                        providers.push(Box::new(OpenAiCompatibleProvider::new(
                            base.clone(),
                            cfg.openai_compat_api_key.clone(),
                            model.clone(),
                        )));
                    }
                }
                "fireworks" => {
                    if let Some(key) = &cfg.fireworks_api_key {
                        providers.push(Box::new(OpenAiCompatibleProvider::fireworks(
                            key.clone(),
                            cfg.fireworks_model.clone(),
                            Some(cfg.fireworks_base_url.clone()),
                        )));
                    }
                }
                "anthropic" => {
                    if let Some(key) = &cfg.anthropic_api_key {
                        providers.push(Box::new(AnthropicProvider::new(
                            key.clone(),
                            cfg.anthropic_model.clone(),
                        )));
                    }
                }
                "ollama" => {
                    providers.push(Box::new(OllamaProvider::new(
                        cfg.ollama_base_url.clone(),
                        cfg.ollama_model.clone(),
                    )));
                }
                "apple_intelligence" => {
                    // Stub only in v1 — never runs in Linux Docker.
                    info!("apple_intelligence stub skipped (not available in Docker)");
                }
                other => warn!("unknown provider in NUDGE_PROVIDER_ORDER: {other}"),
            }
        }
        // Always keep a local heuristic as last resort so the agent loop works offline.
        providers.push(Box::new(HeuristicProvider));
        Self { providers }
    }

    pub fn names(&self) -> Vec<String> {
        self.providers.iter().map(|p| p.name().to_string()).collect()
    }
}

#[async_trait]
impl ModelProvider for FallbackChain {
    fn name(&self) -> &str {
        "fallback_chain"
    }

    async fn classify_remember_intent(
        &self,
        message: &str,
        chat_name: &str,
        memory_hints: &[String],
    ) -> Result<RememberIntentProposal> {
        let mut last_err = anyhow!("no providers configured");
        for p in &self.providers {
            match p
                .classify_remember_intent(message, chat_name, memory_hints)
                .await
            {
                Ok(proposal) => {
                    info!(provider = p.name(), "remember-intent classified");
                    return Ok(proposal);
                }
                Err(e) => {
                    warn!(provider = p.name(), error = %e, "provider failed; trying next");
                    last_err = e;
                }
            }
        }
        Err(last_err)
    }
}

pub fn system_prompt() -> &'static str {
    r#"You extract remember/remind intents from WeChat messages.
Return ONLY a JSON object with this schema:
{
  "has_remember_intent": boolean,
  "title": string|null,
  "datetime_iso": string|null,
  "is_open_ended": boolean,
  "sink_choice": "google_calendar"|"apple_calendar"|"apple_reminder"|"in_app",
  "confidence": number,
  "rationale": string,
  "source_message_ids": string[]
}
confidence: 0.0-1.0. Use high (>=0.85) only when clearly a remember request.
Prefer google_calendar when a concrete datetime exists; apple_reminder/in_app when open-ended.
"#
}

pub fn parse_proposal_json(raw: &str) -> Result<RememberIntentProposal> {
    let trimmed = raw.trim();
    let json_str = extract_json_object(trimmed).unwrap_or(trimmed);
    let value: Value = serde_json::from_str(json_str)
        .or_else(|_| {
            // Some models wrap in markdown fences
            let cleaned = trimmed
                .trim_start_matches("```json")
                .trim_start_matches("```")
                .trim_end_matches("```")
                .trim();
            serde_json::from_str(cleaned)
        })
        .map_err(|e| anyhow!("invalid proposal json: {e}; raw={raw}"))?;

    let sink = value
        .get("sink_choice")
        .and_then(|v| v.as_str())
        .unwrap_or("in_app");
    let sink_choice = match sink {
        "google_calendar" => SinkChoice::GoogleCalendar,
        "apple_calendar" => SinkChoice::AppleCalendar,
        "apple_reminder" => SinkChoice::AppleReminder,
        _ => SinkChoice::InApp,
    };

    Ok(RememberIntentProposal {
        has_remember_intent: value
            .get("has_remember_intent")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        title: value
            .get("title")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        datetime_iso: value
            .get("datetime_iso")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        is_open_ended: value
            .get("is_open_ended")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        sink_choice,
        confidence: value
            .get("confidence")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0)
            .clamp(0.0, 1.0),
        rationale: value
            .get("rationale")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        source_message_ids: value
            .get("source_message_ids")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default(),
    })
}

fn extract_json_object(s: &str) -> Option<&str> {
    let start = s.find('{')?;
    let end = s.rfind('}')?;
    if end > start {
        Some(&s[start..=end])
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wrapped_json() {
        let raw = r#"Here you go:
```json
{"has_remember_intent":true,"title":"Demo","datetime_iso":null,"is_open_ended":true,"sink_choice":"apple_reminder","confidence":0.9,"rationale":"clear ask","source_message_ids":["m1"]}
```"#;
        let p = parse_proposal_json(raw).unwrap();
        assert!(p.has_remember_intent);
        assert_eq!(p.title.as_deref(), Some("Demo"));
        assert!((p.confidence - 0.9).abs() < 1e-6);
    }
}
