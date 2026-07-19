//! Reminder sinks: Google Calendar + optional EventKit helper.

mod eventkit;
mod google;

use anyhow::Result;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use tracing::info;

use crate::config::Config;
use crate::db::Db;
use crate::types::{RememberIntentProposal, SinkChoice};

pub use eventkit::EventKitClient;
pub use google::GoogleCalendarSink;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SinkWriteResult {
    pub provider: String,
    pub external_id: Option<String>,
    pub note: String,
}

#[async_trait]
pub trait ReminderSink: Send + Sync {
    fn name(&self) -> &str;
    async fn available(&self) -> bool;
    async fn create(&self, proposal: &RememberIntentProposal) -> Result<SinkWriteResult>;
}

#[derive(Clone)]
pub struct SinkRouter {
    google: GoogleCalendarSink,
    eventkit: EventKitClient,
    db: Db,
}

impl SinkRouter {
    pub fn new(cfg: &Config, db: Db) -> Self {
        Self {
            google: GoogleCalendarSink::new(cfg, db.clone()),
            eventkit: EventKitClient::new(cfg.eventkit_url.clone()),
            db,
        }
    }

    pub async fn status(&self) -> serde_json::Value {
        serde_json::json!({
            "google_connected": self.google.available().await,
            "eventkit_available": self.eventkit.available().await,
            "eventkit_url": self.eventkit.url(),
        })
    }

    pub async fn write_for_proposal(
        &self,
        proposal: &RememberIntentProposal,
    ) -> Result<Vec<SinkWriteResult>> {
        let mut results = Vec::new();
        let google_ok = self.google.available().await;
        let apple_ok = self.eventkit.available().await;

        match proposal.sink_choice {
            SinkChoice::GoogleCalendar | SinkChoice::InApp => {
                if google_ok {
                    results.push(self.google.create(proposal).await?);
                }
                if apple_ok && !proposal.is_open_ended {
                    results.push(self.eventkit.create_calendar(proposal).await?);
                }
                if results.is_empty() {
                    results.push(self.in_app(proposal, "No calendar sink available; stored in Nudge history"));
                }
            }
            SinkChoice::AppleCalendar => {
                if apple_ok {
                    results.push(self.eventkit.create_calendar(proposal).await?);
                }
                if google_ok {
                    results.push(self.google.create(proposal).await?);
                }
                if results.is_empty() {
                    results.push(self.in_app(
                        proposal,
                        "EventKit helper absent; stored in-app (Apple Calendar skipped)",
                    ));
                }
            }
            SinkChoice::AppleReminder => {
                if apple_ok {
                    results.push(self.eventkit.create_reminder(proposal).await?);
                } else if google_ok {
                    results.push(self.google.create(proposal).await?);
                    results.push(self.in_app(
                        proposal,
                        "EventKit helper absent; wrote Google instead of Apple Reminders",
                    ));
                } else {
                    results.push(self.in_app(
                        proposal,
                        "EventKit helper absent; stored in-app history only",
                    ));
                }
            }
        }

        for r in &results {
            let _ = self.db.audit(
                "sink_write",
                &format!("{}: {}", r.provider, r.note),
                r.external_id.as_deref(),
            );
        }
        info!(count = results.len(), "sink writes complete");
        Ok(results)
    }

    fn in_app(&self, proposal: &RememberIntentProposal, note: &str) -> SinkWriteResult {
        let title = proposal.title.clone().unwrap_or_else(|| "reminder".into());
        let _ = self.db.audit("in_app_reminder", &title, Some(note));
        SinkWriteResult {
            provider: "in_app".into(),
            external_id: None,
            note: note.into(),
        }
    }
}
