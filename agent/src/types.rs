use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ProposalStatus {
    Proposed,
    Created,
    Skipped,
    Dismissed,
    AwaitingFeedback,
    AwaitingEdit,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum SinkChoice {
    GoogleCalendar,
    AppleCalendar,
    AppleReminder,
    InApp,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RememberIntentProposal {
    pub has_remember_intent: bool,
    pub title: Option<String>,
    pub datetime_iso: Option<String>,
    pub is_open_ended: bool,
    pub sink_choice: SinkChoice,
    pub confidence: f64,
    pub rationale: String,
    pub source_message_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IngestMessage {
    pub id: String,
    pub chat_id: String,
    pub chat_name: String,
    pub is_group: bool,
    pub sender: String,
    pub text: String,
    pub timestamp: DateTime<Utc>,
    #[serde(default)]
    pub is_file_transfer: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatInfo {
    pub id: String,
    pub name: String,
    pub is_group: bool,
    pub watched: bool,
    /// Latest ingested message timestamp for this chat, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_activity: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivityEvent {
    pub id: String,
    pub kind: String,
    pub summary: String,
    pub detail: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProposalRecord {
    pub id: Uuid,
    pub message_id: String,
    pub chat_id: String,
    pub title: String,
    pub datetime_iso: Option<String>,
    pub confidence: f64,
    pub status: ProposalStatus,
    pub rationale: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackKind {
    Useful,
    NotUseful,
    Confirm,
    Edit,
    Skip,
    WhyMiss,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ParsedFeedback {
    Choice1,
    Choice2,
    Choice3,
    WhyMiss { text: String },
    FreeText { text: String },
}
