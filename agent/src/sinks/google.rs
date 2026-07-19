use anyhow::{anyhow, Context, Result};
use async_trait::async_trait;
use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tracing::warn;

use super::{ReminderSink, SinkWriteResult};
use crate::config::Config;
use crate::db::Db;
use crate::types::RememberIntentProposal;

#[derive(Clone)]
pub struct GoogleCalendarSink {
    client_id: Option<String>,
    client_secret: Option<String>,
    redirect_uri: String,
    timezone: String,
    db: Db,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoogleTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at: Option<i64>,
}

impl GoogleCalendarSink {
    pub fn new(cfg: &Config, db: Db) -> Self {
        Self {
            client_id: cfg.google_client_id.clone(),
            client_secret: cfg.google_client_secret.clone(),
            redirect_uri: cfg.google_redirect_uri.clone(),
            timezone: cfg.timezone.clone(),
            db,
        }
    }

    pub fn oauth_configured(&self) -> bool {
        self.client_id.is_some() && self.client_secret.is_some()
    }

    pub fn auth_url(&self) -> Option<String> {
        let client_id = self.client_id.as_ref()?;
        let scope = urlencoding::encode(
            "https://www.googleapis.com/auth/calendar.events",
        );
        let redirect = urlencoding::encode(&self.redirect_uri);
        Some(format!(
            "https://accounts.google.com/o/oauth2/v2/auth?client_id={client_id}&redirect_uri={redirect}&response_type=code&scope={scope}&access_type=offline&prompt=consent"
        ))
    }

    pub async fn exchange_code(&self, code: &str) -> Result<()> {
        let client_id = self
            .client_id
            .as_ref()
            .ok_or_else(|| anyhow!("GOOGLE_CLIENT_ID not set"))?;
        let client_secret = self
            .client_secret
            .as_ref()
            .ok_or_else(|| anyhow!("GOOGLE_CLIENT_SECRET not set"))?;
        let client = reqwest::Client::new();
        let resp = client
            .post("https://oauth2.googleapis.com/token")
            .form(&[
                ("code", code),
                ("client_id", client_id.as_str()),
                ("client_secret", client_secret.as_str()),
                ("redirect_uri", self.redirect_uri.as_str()),
                ("grant_type", "authorization_code"),
            ])
            .send()
            .await
            .context("google token exchange")?;
        let status = resp.status();
        let body: Value = resp.json().await?;
        if !status.is_success() {
            return Err(anyhow!("google token error {status}: {body}"));
        }
        let tokens = GoogleTokens {
            access_token: body["access_token"]
                .as_str()
                .ok_or_else(|| anyhow!("missing access_token"))?
                .to_string(),
            refresh_token: body["refresh_token"].as_str().map(|s| s.to_string()),
            expires_at: body["expires_in"].as_i64().map(|s| Utc::now().timestamp() + s),
        };
        self.db
            .put_sink_payload("google", &serde_json::to_string(&tokens)?)?;
        Ok(())
    }

    async fn access_token(&self) -> Result<Option<String>> {
        let Some(raw) = self.db.get_sink_payload("google")? else {
            return Ok(None);
        };
        let mut tokens: GoogleTokens = serde_json::from_str(&raw)?;
        let needs_refresh = tokens
            .expires_at
            .map(|exp| exp < Utc::now().timestamp() + 60)
            .unwrap_or(false);
        if needs_refresh {
            if let (Some(refresh), Some(cid), Some(secret)) = (
                tokens.refresh_token.clone(),
                self.client_id.clone(),
                self.client_secret.clone(),
            ) {
                match refresh_token(&cid, &secret, &refresh).await {
                    Ok(new_tokens) => {
                        tokens = new_tokens;
                        self.db
                            .put_sink_payload("google", &serde_json::to_string(&tokens)?)?;
                    }
                    Err(e) => warn!(error = %e, "google refresh failed"),
                }
            }
        }
        Ok(Some(tokens.access_token))
    }
}

async fn refresh_token(client_id: &str, client_secret: &str, refresh: &str) -> Result<GoogleTokens> {
    let client = reqwest::Client::new();
    let resp = client
        .post("https://oauth2.googleapis.com/token")
        .form(&[
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("refresh_token", refresh),
            ("grant_type", "refresh_token"),
        ])
        .send()
        .await?;
    let status = resp.status();
    let body: Value = resp.json().await?;
    if !status.is_success() {
        return Err(anyhow!("refresh failed {status}: {body}"));
    }
    Ok(GoogleTokens {
        access_token: body["access_token"]
            .as_str()
            .ok_or_else(|| anyhow!("missing access_token"))?
            .to_string(),
        refresh_token: Some(refresh.to_string()),
        expires_at: body["expires_in"].as_i64().map(|s| Utc::now().timestamp() + s),
    })
}

#[async_trait]
impl ReminderSink for GoogleCalendarSink {
    fn name(&self) -> &str {
        "google_calendar"
    }

    async fn available(&self) -> bool {
        self.access_token().await.ok().flatten().is_some()
    }

    async fn create(&self, proposal: &RememberIntentProposal) -> Result<SinkWriteResult> {
        let token = self
            .access_token()
            .await?
            .ok_or_else(|| anyhow!("google not connected"))?;
        let title = proposal
            .title
            .clone()
            .unwrap_or_else(|| "Nudge reminder".into());
        let start = proposal
            .datetime_iso
            .clone()
            .unwrap_or_else(|| (Utc::now() + Duration::hours(1)).to_rfc3339());
        let end = chrono::DateTime::parse_from_rfc3339(&start)
            .map(|d| (d + Duration::hours(1)).to_rfc3339())
            .unwrap_or_else(|_| start.clone());

        let client = reqwest::Client::new();
        let resp = client
            .post("https://www.googleapis.com/calendar/v3/calendars/primary/events")
            .bearer_auth(&token)
            .json(&json!({
                "summary": title,
                "description": format!("Created by Nudge\n{}", proposal.rationale),
                "start": { "dateTime": start, "timeZone": self.timezone },
                "end": { "dateTime": end, "timeZone": self.timezone },
            }))
            .send()
            .await
            .context("google calendar create")?;
        let status = resp.status();
        let body: Value = resp.json().await?;
        if !status.is_success() {
            return Err(anyhow!("google calendar create {status}: {body}"));
        }
        Ok(SinkWriteResult {
            provider: "google_calendar".into(),
            external_id: body["id"].as_str().map(|s| s.to_string()),
            note: format!("Created Google event: {title}"),
        })
    }
}
