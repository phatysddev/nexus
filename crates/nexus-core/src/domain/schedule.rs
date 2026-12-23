use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobRunRecord {
    pub id: i64,
    pub job_id: String,
    pub agent_id: String,
    pub cron: String,
    pub status: String,
    pub summary: String,
    pub started_at: i64,
    pub finished_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityRecord {
    pub id: i64,
    pub ts: i64,
    pub kind: String,
    pub agent_id: String,
    pub title: String,
    pub detail: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduledJobView {
    pub id: String,
    pub label: String,
    pub agent_id: String,
    pub cron: String,
    pub prompt: String,
    pub enabled: bool,
    pub last_status: Option<String>,
    pub last_run_at: Option<i64>,
    pub last_summary: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarEventView {
    pub id: String,
    pub title: String,
    pub start: String,
    pub end: String,
    pub calendar: String,
    pub location: Option<String>,
    pub attendees: Vec<String>,
    pub source: String,
    #[serde(default)]
    pub is_mock: bool,
}
