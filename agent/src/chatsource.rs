//! HTTP client for the Python ChatSource sidecar.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::types::ChatInfo;

#[derive(Clone)]
pub struct ChatSourceClient {
    base: String,
    http: reqwest::Client,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct LoginStatus {
    pub status: String,
    pub qr_data_url: Option<String>,
    pub user_name: Option<String>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub bridge: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SendRequest {
    pub chat_id: String,
    pub text: String,
}

impl ChatSourceClient {
    pub fn new(base: String) -> Self {
        Self {
            base: base.trim_end_matches('/').to_string(),
            http: reqwest::Client::new(),
        }
    }

    pub async fn health(&self) -> Result<Value> {
        let resp = self
            .http
            .get(format!("{}/health", self.base))
            .send()
            .await
            .context("chatsource health")?;
        Ok(resp.json().await?)
    }

    pub async fn login_status(&self) -> Result<LoginStatus> {
        let resp = self
            .http
            .get(format!("{}/login/status", self.base))
            .send()
            .await
            .context("chatsource login status")?;
        Ok(resp.json().await?)
    }

    pub async fn login_refresh(&self) -> Result<LoginStatus> {
        let resp = self
            .http
            .post(format!("{}/login/refresh", self.base))
            .send()
            .await
            .context("chatsource login refresh")?;
        if !resp.status().is_success() {
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("chatsource login refresh failed: {body}");
        }
        Ok(resp.json().await?)
    }

    pub async fn seed_watched(&self, chat_ids: &[String]) -> Result<()> {
        let resp = self
            .http
            .post(format!("{}/watched/seed", self.base))
            .json(&serde_json::json!({ "chat_ids": chat_ids }))
            .send()
            .await
            .context("chatsource seed watched")?;
        if !resp.status().is_success() {
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("chatsource seed watched failed: {body}");
        }
        Ok(())
    }

    pub async fn list_chats(&self) -> Result<Vec<ChatInfo>> {
        let resp = self
            .http
            .get(format!("{}/chats", self.base))
            .send()
            .await
            .context("chatsource chats")?;
        Ok(resp.json().await?)
    }

    pub async fn set_watched(&self, chat_id: &str, watched: bool) -> Result<()> {
        self.http
            .post(format!("{}/chats/{}/watch", self.base, chat_id))
            .json(&serde_json::json!({ "watched": watched }))
            .send()
            .await
            .context("chatsource set watch")?;
        Ok(())
    }

    pub async fn send_file_transfer(&self, text: &str) -> Result<()> {
        self.send("filehelper", text).await
    }

    pub async fn send(&self, chat_id: &str, text: &str) -> Result<()> {
        let resp = self
            .http
            .post(format!("{}/send", self.base))
            .json(&SendRequest {
                chat_id: chat_id.into(),
                text: text.into(),
            })
            .send()
            .await
            .context("chatsource send")?;
        if !resp.status().is_success() {
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("chatsource send failed: {body}");
        }
        Ok(())
    }
}
