use anyhow::{anyhow, Context, Result};
use async_trait::async_trait;
use serde_json::{json, Value};

use super::{parse_proposal_json, system_prompt, ModelProvider};
use crate::types::RememberIntentProposal;

pub struct AnthropicProvider {
    api_key: String,
    model: String,
}

impl AnthropicProvider {
    pub fn new(api_key: String, model: String) -> Self {
        Self { api_key, model }
    }
}

#[async_trait]
impl ModelProvider for AnthropicProvider {
    fn name(&self) -> &str {
        "anthropic"
    }

    async fn classify_remember_intent(
        &self,
        message: &str,
        chat_name: &str,
        memory_hints: &[String],
    ) -> Result<RememberIntentProposal> {
        let hints = memory_hints.join("\n- ");
        let user = format!(
            "Chat: {chat_name}\nMemory hints:\n- {hints}\n\nMessage:\n{message}\n\nReturn JSON only."
        );
        let client = reqwest::Client::new();
        let resp = client
            .post("https://api.anthropic.com/v1/messages")
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", "2023-06-01")
            .json(&json!({
                "model": self.model,
                "max_tokens": 1024,
                "system": system_prompt(),
                "messages": [{"role": "user", "content": user}]
            }))
            .send()
            .await
            .context("anthropic request")?;
        let status = resp.status();
        let body: Value = resp.json().await.context("anthropic json")?;
        if !status.is_success() {
            return Err(anyhow!("anthropic status {status}: {body}"));
        }
        let content = body["content"]
            .as_array()
            .and_then(|arr| arr.iter().find(|b| b["type"] == "text"))
            .and_then(|b| b["text"].as_str())
            .ok_or_else(|| anyhow!("missing text in anthropic response: {body}"))?;
        parse_proposal_json(content)
    }
}
