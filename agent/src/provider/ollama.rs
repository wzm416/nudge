use anyhow::{anyhow, Context, Result};
use async_trait::async_trait;
use serde_json::{json, Value};

use super::{parse_proposal_json, system_prompt, ModelProvider};
use crate::types::RememberIntentProposal;

pub struct OllamaProvider {
    base_url: String,
    model: String,
}

impl OllamaProvider {
    pub fn new(base_url: String, model: String) -> Self {
        Self { base_url, model }
    }
}

#[async_trait]
impl ModelProvider for OllamaProvider {
    fn name(&self) -> &str {
        "ollama"
    }

    async fn classify_remember_intent(
        &self,
        message: &str,
        chat_name: &str,
        memory_hints: &[String],
    ) -> Result<RememberIntentProposal> {
        let hints = memory_hints.join("\n- ");
        let prompt = format!(
            "{}\n\nChat: {chat_name}\nMemory hints:\n- {hints}\n\nMessage:\n{message}\n\nJSON:",
            system_prompt()
        );
        let client = reqwest::Client::new();
        let url = format!("{}/api/generate", self.base_url.trim_end_matches('/'));
        let resp = client
            .post(&url)
            .json(&json!({
                "model": self.model,
                "prompt": prompt,
                "stream": false,
                "format": "json"
            }))
            .send()
            .await
            .context("ollama request")?;
        let status = resp.status();
        let body: Value = resp.json().await.context("ollama json")?;
        if !status.is_success() {
            return Err(anyhow!("ollama status {status}: {body}"));
        }
        let content = body["response"]
            .as_str()
            .ok_or_else(|| anyhow!("missing response in ollama body: {body}"))?;
        parse_proposal_json(content)
    }
}
