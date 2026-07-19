//! Optional host-side EventKit helper protocol.
//! Detect/skip cleanly when the helper is absent.

use anyhow::{anyhow, Result};
use serde_json::{json, Value};
use tracing::debug;

use super::SinkWriteResult;
use crate::types::RememberIntentProposal;

#[derive(Clone)]
pub struct EventKitClient {
    url: Option<String>,
}

impl EventKitClient {
    pub fn new(url: Option<String>) -> Self {
        Self { url }
    }

    pub fn url(&self) -> Option<&str> {
        self.url.as_deref()
    }

    pub async fn available(&self) -> bool {
        let Some(base) = &self.url else {
            return false;
        };
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(2))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        match client.get(format!("{}/health", base.trim_end_matches('/'))).send().await {
            Ok(resp) if resp.status().is_success() => true,
            Ok(_) | Err(_) => {
                debug!("EventKit helper not reachable; skipping Apple sinks");
                false
            }
        }
    }

    pub async fn create_calendar(&self, proposal: &RememberIntentProposal) -> Result<SinkWriteResult> {
        self.create(proposal, "calendar").await
    }

    pub async fn create_reminder(&self, proposal: &RememberIntentProposal) -> Result<SinkWriteResult> {
        self.create(proposal, "reminder").await
    }

    async fn create(&self, proposal: &RememberIntentProposal, kind: &str) -> Result<SinkWriteResult> {
        let base = self
            .url
            .as_ref()
            .ok_or_else(|| anyhow!("EventKit URL not configured"))?;
        if !self.available().await {
            return Err(anyhow!("EventKit helper absent"));
        }
        let title = proposal
            .title
            .clone()
            .unwrap_or_else(|| "Nudge reminder".into());
        let client = reqwest::Client::new();
        let resp = client
            .post(format!("{}/v1/create", base.trim_end_matches('/')))
            .json(&json!({
                "kind": kind,
                "title": title,
                "datetime_iso": proposal.datetime_iso,
                "notes": proposal.rationale,
            }))
            .send()
            .await?;
        let status = resp.status();
        let body: Value = resp.json().await.unwrap_or_else(|_| json!({}));
        if !status.is_success() {
            return Err(anyhow!("eventkit create {status}: {body}"));
        }
        Ok(SinkWriteResult {
            provider: format!("eventkit_{kind}"),
            external_id: body["id"].as_str().map(|s| s.to_string()),
            note: format!("Created Apple {kind}: {title}"),
        })
    }
}
