use serde::Serialize;
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UsageRecord {
    pub ts: i64,
    pub provider: String,
    pub model: String,
    pub tier: String,
    pub kind: String,
    pub input_tokens: u64,
    pub cached_tokens: u64,
    pub output_tokens: u64,
    pub images: u64,
    pub cost_usd: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderUsageTotals {
    pub provider: String,
    pub input_tokens: u64,
    pub cached_tokens: u64,
    pub output_tokens: u64,
    pub images: u64,
    pub cost_usd: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StoredMessage {
    pub id: i64,
    pub ts: i64,
    pub conversation_id: String,
    pub role: String,
    pub content: String,
    pub model: Option<String>,
    pub agent: Option<String>,
    pub cost_usd: f64,
}

// ---------------------------------------------------------------------------
// Budget
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BudgetLevel {
    /// Below the downgrade threshold.
    Normal,
    /// ≥ downgrade threshold (75%): `planning` → `primary`.
    Downgrade,
    /// ≥ pause threshold (90%): pause background jobs, chat → `triage`.
    Pause,
    /// ≥ 100%: provider must not be used.
    Exhausted,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetStatus {
    pub provider: String,
    pub month: String,
    pub spent_usd: f64,
    /// `None` = no cap configured for this provider.
    pub cap_usd: Option<f64>,
    pub fraction: f64,
    pub level: BudgetLevel,
}

impl BudgetStatus {
    /// Percentage of the monthly budget spent (`0.0` when uncapped).
    pub fn percentage(&self) -> f64 {
        self.fraction * 100.0
    }
}
