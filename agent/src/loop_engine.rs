//! Smart-mode agent loop: ingest → memory → classify → auto/ask/skip → sinks + FT feedback.

use std::sync::Arc;

use anyhow::Result;
use tracing::{info, warn};

use crate::chatsource::ChatSourceClient;
use crate::db::Db;
use crate::feedback::{
    format_ask_prompt, format_created_prompt, format_edit_prompt, parse_file_transfer_reply,
};
use crate::provider::ModelProvider;
use crate::sinks::SinkRouter;
use crate::types::{
    FeedbackKind, IngestMessage, ParsedFeedback, ProposalStatus, RememberIntentProposal, SinkChoice,
};

const HIGH: f64 = 0.85;
const LOW: f64 = 0.45;

pub struct AgentLoop {
    pub db: Db,
    pub provider: Arc<dyn ModelProvider>,
    pub chatsource: ChatSourceClient,
    pub sinks: SinkRouter,
}

impl AgentLoop {
    pub async fn handle_ingest(&self, msg: IngestMessage) -> Result<()> {
        let is_new = self.db.insert_message_if_new(
            &msg.id,
            &msg.chat_id,
            &msg.chat_name,
            &msg.sender,
            &msg.text,
            msg.timestamp,
            msg.is_file_transfer,
        )?;
        if !is_new {
            info!(id = %msg.id, "dedupe: message already ingested");
            return Ok(());
        }

        self.db.audit(
            "ingest",
            &format!("{}: {}", msg.chat_name, truncate(&msg.text, 80)),
            Some(&msg.id),
        )?;

        if self.db.is_paused()? {
            self.db
                .audit("paused_skip", "agent paused; message stored only", Some(&msg.id))?;
            return Ok(());
        }

        if msg.is_file_transfer {
            return self.handle_file_transfer_reply(&msg).await;
        }

        // ChatSource only forwards watched chats; treat first sighting as watched.
        let watched = self.db.watched_or(&msg.chat_id, true)?;
        let _ = self.db.upsert_chat(&crate::types::ChatInfo {
            id: msg.chat_id.clone(),
            name: msg.chat_name.clone(),
            is_group: msg.is_group,
            watched,
            last_activity: None,
        });
        if !watched {
            return Ok(());
        }

        let mut hints = self.db.memory_snippets(&msg.chat_id, 12)?;
        let suppress = self.db.suppress_score(&msg.chat_id, &msg.text)?;
        let boost = self.db.must_catch_boost(&msg.chat_id, &msg.text)?;
        if suppress > 0.0 {
            hints.push(format!("suppress: similar patterns weight={suppress}"));
        }
        if boost > 0.0 {
            hints.push(format!("must_catch: similar patterns weight={boost}"));
        }

        let mut proposal = self
            .provider
            .classify_remember_intent(&msg.text, &msg.chat_name, &hints)
            .await?;
        proposal.source_message_ids = vec![msg.id.clone()];
        proposal.confidence =
            (proposal.confidence + boost * 0.05 - suppress * 0.08).clamp(0.0, 1.0);

        if !proposal.has_remember_intent || proposal.confidence < LOW {
            let id = self.db.save_proposal(
                &msg.id,
                &msg.chat_id,
                &proposal,
                ProposalStatus::Skipped,
            )?;
            self.db.audit(
                "skip",
                &format!("low confidence {:.2}", proposal.confidence),
                Some(&id.to_string()),
            )?;
            return Ok(());
        }

        if proposal.confidence >= HIGH && suppress < 1.0 {
            self.auto_create(&msg, &proposal).await?;
        } else {
            self.ask_user(&msg, &proposal).await?;
        }
        Ok(())
    }

    async fn auto_create(&self, msg: &IngestMessage, proposal: &RememberIntentProposal) -> Result<()> {
        let sink_notes = self.sinks.write_for_proposal(proposal).await?;
        let id = self.db.save_proposal(
            &msg.id,
            &msg.chat_id,
            proposal,
            ProposalStatus::AwaitingFeedback,
        )?;
        self.db.set_pref("pending_action", "auto")?;
        let title = proposal.title.clone().unwrap_or_else(|| "reminder".into());
        let prompt = format_created_prompt(
            &title,
            proposal.datetime_iso.as_deref(),
            &msg.chat_name,
            &truncate(&msg.text, 120),
        );
        let extra = sink_notes
            .iter()
            .map(|s| s.note.as_str())
            .collect::<Vec<_>>()
            .join("; ");
        let full = if extra.is_empty() {
            prompt
        } else {
            format!("{prompt}\n({extra})")
        };
        if let Err(e) = self.chatsource.send_file_transfer(&full).await {
            warn!(error = %e, "failed to send File Transfer prompt");
        }
        self.db
            .audit("auto_created", &title, Some(&format!("proposal={id}")))?;
        Ok(())
    }

    async fn ask_user(&self, msg: &IngestMessage, proposal: &RememberIntentProposal) -> Result<()> {
        let id = self
            .db
            .save_proposal(&msg.id, &msg.chat_id, proposal, ProposalStatus::Proposed)?;
        self.db
            .update_proposal_status(id, ProposalStatus::AwaitingFeedback)?;
        self.db.set_pref("pending_action", "ask")?;
        let title = proposal.title.clone().unwrap_or_else(|| "reminder".into());
        let prompt = format_ask_prompt(
            &title,
            proposal.datetime_iso.as_deref(),
            &msg.chat_name,
            &truncate(&msg.text, 120),
        );
        if let Err(e) = self.chatsource.send_file_transfer(&prompt).await {
            warn!(error = %e, "failed to send ask prompt");
        }
        self.db.audit("ask", &title, Some(&id.to_string()))?;
        Ok(())
    }

    async fn handle_file_transfer_reply(&self, msg: &IngestMessage) -> Result<()> {
        match parse_file_transfer_reply(&msg.text) {
            ParsedFeedback::WhyMiss { text } => {
                self.db
                    .add_feedback(None, FeedbackKind::WhyMiss, Some(&text))?;
                self.db.add_example("must_catch", None, &text, 2.0)?;
                self.db.audit("why_miss", &truncate(&text, 120), None)?;
                let _ = self
                    .chatsource
                    .send_file_transfer(
                        "[Nudge] Noted as must-catch. Similar asks will be created more readily.",
                    )
                    .await;
            }
            ParsedFeedback::Choice1 => self.apply_choice1().await?,
            ParsedFeedback::Choice2 => self.apply_choice2().await?,
            ParsedFeedback::Choice3 => self.apply_choice3().await?,
            ParsedFeedback::FreeText { text } => self.apply_free_text(&text).await?,
        }
        Ok(())
    }

    async fn apply_choice1(&self) -> Result<()> {
        let Some(p) = self.db.latest_awaiting_proposal()? else {
            let _ = self
                .chatsource
                .send_file_transfer("[Nudge] No pending reminder to confirm.")
                .await;
            return Ok(());
        };

        if self.db.get_pref("pending_action")?.as_deref() == Some("ask") {
            let proposal = RememberIntentProposal {
                has_remember_intent: true,
                title: Some(p.title.clone()),
                datetime_iso: p.datetime_iso.clone(),
                is_open_ended: p.datetime_iso.is_none(),
                sink_choice: SinkChoice::GoogleCalendar,
                confidence: p.confidence,
                rationale: p.rationale.clone(),
                source_message_ids: vec![p.message_id.clone()],
            };
            let _ = self.sinks.write_for_proposal(&proposal).await?;
            self.db
                .update_proposal_status(p.id, ProposalStatus::Created)?;
            self.db
                .add_feedback(Some(p.id), FeedbackKind::Confirm, None)?;
            self.db
                .add_example("prefer", Some(&p.chat_id), &p.title, 1.2)?;
            let _ = self
                .chatsource
                .send_file_transfer(&format!("[Nudge] Created: {}", p.title))
                .await;
        } else {
            self.db
                .update_proposal_status(p.id, ProposalStatus::Created)?;
            self.db
                .add_feedback(Some(p.id), FeedbackKind::Useful, None)?;
            self.db
                .add_example("prefer", Some(&p.chat_id), &p.title, 1.5)?;
            let _ = self
                .chatsource
                .send_file_transfer("[Nudge] Thanks — marked useful.")
                .await;
        }
        self.db.set_pref("pending_action", "none")?;
        self.db
            .audit("feedback_1", &p.title, Some(&p.id.to_string()))?;
        Ok(())
    }

    async fn apply_choice2(&self) -> Result<()> {
        let Some(p) = self.db.latest_awaiting_proposal()? else {
            return Ok(());
        };
        if self.db.get_pref("pending_action")?.as_deref() == Some("ask") {
            self.db
                .update_proposal_status(p.id, ProposalStatus::AwaitingEdit)?;
            self.db.set_pref("pending_action", "edit")?;
            let _ = self
                .chatsource
                .send_file_transfer(&format_edit_prompt())
                .await;
            self.db.add_feedback(Some(p.id), FeedbackKind::Edit, None)?;
        } else {
            self.db
                .update_proposal_status(p.id, ProposalStatus::Dismissed)?;
            self.db
                .add_feedback(Some(p.id), FeedbackKind::NotUseful, None)?;
            self.db
                .add_example("suppress", Some(&p.chat_id), &p.title, 1.5)?;
            self.db.set_pref("pending_action", "none")?;
            let _ = self
                .chatsource
                .send_file_transfer("[Nudge] Got it — will suppress similar reminders.")
                .await;
        }
        self.db
            .audit("feedback_2", &p.title, Some(&p.id.to_string()))?;
        Ok(())
    }

    async fn apply_choice3(&self) -> Result<()> {
        let Some(p) = self.db.latest_awaiting_proposal()? else {
            return Ok(());
        };
        if self.db.get_pref("pending_action")?.as_deref() == Some("ask") {
            self.db
                .update_proposal_status(p.id, ProposalStatus::Skipped)?;
            self.db.add_feedback(Some(p.id), FeedbackKind::Skip, None)?;
            self.db
                .add_example("suppress", Some(&p.chat_id), &p.title, 0.8)?;
            self.db.set_pref("pending_action", "none")?;
            let _ = self.chatsource.send_file_transfer("[Nudge] Skipped.").await;
        } else {
            self.db
                .update_proposal_status(p.id, ProposalStatus::AwaitingEdit)?;
            self.db.set_pref("pending_action", "edit")?;
            let _ = self
                .chatsource
                .send_file_transfer(&format_edit_prompt())
                .await;
            self.db.add_feedback(Some(p.id), FeedbackKind::Edit, None)?;
        }
        self.db
            .audit("feedback_3", &p.title, Some(&p.id.to_string()))?;
        Ok(())
    }

    async fn apply_free_text(&self, text: &str) -> Result<()> {
        if self.db.get_pref("pending_action")?.as_deref() != Some("edit") {
            return Ok(());
        }
        let Some(p) = self.db.latest_awaiting_proposal()? else {
            return Ok(());
        };
        let title = if text.chars().count() > 40 {
            p.title.clone()
        } else {
            text.to_string()
        };
        let proposal = RememberIntentProposal {
            has_remember_intent: true,
            title: Some(title),
            datetime_iso: Some(text.to_string()),
            is_open_ended: false,
            sink_choice: SinkChoice::GoogleCalendar,
            confidence: p.confidence,
            rationale: format!("edited by user: {text}"),
            source_message_ids: vec![p.message_id.clone()],
        };
        let _ = self.sinks.write_for_proposal(&proposal).await?;
        self.db
            .update_proposal_status(p.id, ProposalStatus::Created)?;
        self.db
            .add_feedback(Some(p.id), FeedbackKind::Edit, Some(text))?;
        self.db
            .add_example("prefer", Some(&p.chat_id), text, 1.3)?;
        self.db.set_pref("pending_action", "none")?;
        let _ = self
            .chatsource
            .send_file_transfer(&format!("[Nudge] Updated reminder from: {text}"))
            .await;
        self.db
            .audit("feedback_edit", text, Some(&p.id.to_string()))?;
        Ok(())
    }
}

fn truncate(s: &str, max: usize) -> String {
    let mut t: String = s.chars().take(max).collect();
    if s.chars().count() > max {
        t.push('…');
    }
    t
}
