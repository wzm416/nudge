//! Offline fallback when no cloud/local LLM is reachable.

use anyhow::Result;
use async_trait::async_trait;
use chrono::{Duration, Utc};

use super::ModelProvider;
use crate::types::{RememberIntentProposal, SinkChoice};

pub struct HeuristicProvider;

const CUES: &[&str] = &[
    "remember",
    "remind",
    "don't forget",
    "dont forget",
    "记得",
    "别忘",
    "提醒",
    "不要忘记",
];

#[async_trait]
impl ModelProvider for HeuristicProvider {
    fn name(&self) -> &str {
        "heuristic"
    }

    async fn classify_remember_intent(
        &self,
        message: &str,
        _chat_name: &str,
        memory_hints: &[String],
    ) -> Result<RememberIntentProposal> {
        let lower = message.to_lowercase();
        let has = CUES.iter().any(|c| lower.contains(c) || message.contains(c));
        let must = memory_hints.iter().any(|h| h.starts_with("must_catch:"));
        let suppress = memory_hints.iter().any(|h| h.starts_with("suppress:"));

        if !has && !must {
            return Ok(RememberIntentProposal {
                has_remember_intent: false,
                title: None,
                datetime_iso: None,
                is_open_ended: true,
                sink_choice: SinkChoice::InApp,
                confidence: 0.05,
                rationale: "no remember cues".into(),
                source_message_ids: vec![],
            });
        }

        let mut confidence: f64 = if has { 0.72 } else { 0.55 };
        if must {
            confidence = (confidence + 0.2).min(0.95);
        }
        if suppress {
            confidence = (confidence - 0.35).max(0.1);
        }

        let title = message.chars().take(80).collect::<String>();
        let has_timeish = ["明天", "后天", "周", "friday", "thursday", "am", "pm", ":"]
            .iter()
            .any(|t| lower.contains(t) || message.contains(t));
        let datetime_iso = if has_timeish {
            Some((Utc::now() + Duration::days(1)).to_rfc3339())
        } else {
            None
        };

        Ok(RememberIntentProposal {
            has_remember_intent: true,
            title: Some(title),
            datetime_iso: datetime_iso.clone(),
            is_open_ended: datetime_iso.is_none(),
            sink_choice: if datetime_iso.is_some() {
                SinkChoice::GoogleCalendar
            } else {
                SinkChoice::AppleReminder
            },
            confidence,
            rationale: "heuristic cue match".into(),
            source_message_ids: vec![],
        })
    }
}
