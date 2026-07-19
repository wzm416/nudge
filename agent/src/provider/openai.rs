use anyhow::{anyhow, Context, Result};
use async_trait::async_trait;
use serde_json::{json, Value};

use super::{parse_proposal_json, system_prompt, ModelProvider};
use crate::types::RememberIntentProposal;

pub struct OpenAiProvider {
    api_key: String,
    model: String,
    base_url: String,
    name: String,
}

impl OpenAiProvider {
    pub fn new(api_key: String, model: String) -> Self {
        Self {
            api_key,
            model,
            base_url: "https://api.openai.com/v1".into(),
            name: "openai".into(),
        }
    }
}

pub struct OpenAiCompatibleProvider {
    inner: OpenAiProvider,
}

impl OpenAiCompatibleProvider {
    pub fn new(base_url: String, api_key: Option<String>, model: String) -> Self {
        Self::with_name("openai_compat", base_url, api_key, model)
    }

    pub fn with_name(
        name: impl Into<String>,
        base_url: String,
        api_key: Option<String>,
        model: String,
    ) -> Self {
        let base = base_url.trim_end_matches('/').to_string();
        Self {
            inner: OpenAiProvider {
                api_key: api_key.unwrap_or_default(),
                model,
                base_url: base,
                name: name.into(),
            },
        }
    }

    /// Fireworks OpenAI-compatible inference API.
    pub fn fireworks(api_key: String, model: String, base_url: Option<String>) -> Self {
        let base = base_url.unwrap_or_else(|| "https://api.fireworks.ai/inference/v1".into());
        Self::with_name("fireworks", base, Some(api_key), model)
    }
}

async fn chat_completions(
    base_url: &str,
    api_key: &str,
    model: &str,
    user: &str,
) -> Result<String> {
    let client = reqwest::Client::new();
    let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
    let mut req = client.post(&url).json(&json!({
        "model": model,
        "temperature": 0.1,
        "response_format": { "type": "json_object" },
        "messages": [
            {"role": "system", "content": system_prompt()},
            {"role": "user", "content": user}
        ]
    }));
    if !api_key.is_empty() {
        req = req.bearer_auth(api_key);
    }
    let resp = req.send().await.context("openai request")?;
    let status = resp.status();
    let body: Value = resp.json().await.context("openai json")?;
    if !status.is_success() {
        return Err(anyhow!("openai status {status}: {body}"));
    }
    body["choices"][0]["message"]["content"]
        .as_str()
        .map(|s| s.to_string())
        .ok_or_else(|| anyhow!("missing content in openai response: {body}"))
}

#[async_trait]
impl ModelProvider for OpenAiProvider {
    fn name(&self) -> &str {
        &self.name
    }

    async fn classify_remember_intent(
        &self,
        message: &str,
        chat_name: &str,
        memory_hints: &[String],
    ) -> Result<RememberIntentProposal> {
        let hints = memory_hints.join("\n- ");
        let user = format!(
            "Chat: {chat_name}\nMemory hints:\n- {hints}\n\nMessage:\n{message}"
        );
        let content = chat_completions(&self.base_url, &self.api_key, &self.model, &user).await?;
        parse_proposal_json(&content)
    }
}

#[async_trait]
impl ModelProvider for OpenAiCompatibleProvider {
    fn name(&self) -> &str {
        self.inner.name()
    }

    async fn classify_remember_intent(
        &self,
        message: &str,
        chat_name: &str,
        memory_hints: &[String],
    ) -> Result<RememberIntentProposal> {
        self.inner
            .classify_remember_intent(message, chat_name, memory_hints)
            .await
    }
}
