//! SQLite persistence: API usage log, message history, and the Budget Guard.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::config::BudgetConfig;

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("could not create database directory {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

pub type Result<T> = std::result::Result<T, DbError>;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS api_usage (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    ts            INTEGER NOT NULL,              -- unix seconds (UTC)
    provider      TEXT    NOT NULL,
    model         TEXT    NOT NULL,
    tier          TEXT    NOT NULL,
    kind          TEXT    NOT NULL,              -- 'chat' | 'image'
    input_tokens  INTEGER NOT NULL DEFAULT 0,
    cached_tokens INTEGER NOT NULL DEFAULT 0,
    output_tokens INTEGER NOT NULL DEFAULT 0,
    images        INTEGER NOT NULL DEFAULT 0,
    cost_usd      REAL    NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_api_usage_provider_ts ON api_usage(provider, ts);

CREATE TABLE IF NOT EXISTS messages (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    ts              INTEGER NOT NULL,
    conversation_id TEXT    NOT NULL,
    role            TEXT    NOT NULL,
    content         TEXT    NOT NULL,
    model           TEXT,
    agent           TEXT,
    cost_usd        REAL    NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_messages_conv ON messages(conversation_id, id);

CREATE TABLE IF NOT EXISTS approvals (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    run_id       TEXT    NOT NULL,
    agent_id     TEXT    NOT NULL,
    project_name TEXT    NOT NULL DEFAULT 'Personal Workspace',
    server_id    TEXT    NOT NULL,
    tool_name    TEXT    NOT NULL,
    action_label TEXT    NOT NULL,
    destination  TEXT    NOT NULL,
    risk_level   TEXT    NOT NULL,
    status       TEXT    NOT NULL DEFAULT 'pending',
    payload_json TEXT    NOT NULL DEFAULT '{}',
    created_at   INTEGER NOT NULL,
    resolved_at  INTEGER
);
CREATE INDEX IF NOT EXISTS idx_approvals_status_created ON approvals(status, created_at DESC);

CREATE TABLE IF NOT EXISTS audit_log (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    ts          INTEGER NOT NULL,
    approval_id INTEGER,
    agent_id    TEXT    NOT NULL,
    action      TEXT    NOT NULL,
    outcome     TEXT    NOT NULL,
    detail      TEXT    NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_audit_log_ts ON audit_log(ts DESC);

CREATE TABLE IF NOT EXISTS job_runs (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    job_id      TEXT    NOT NULL,
    agent_id    TEXT    NOT NULL,
    cron        TEXT    NOT NULL,
    status      TEXT    NOT NULL,
    summary     TEXT    NOT NULL,
    started_at  INTEGER NOT NULL,
    finished_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_job_runs_job_finished ON job_runs(job_id, finished_at DESC);

CREATE TABLE IF NOT EXISTS activity_log (
    id       INTEGER PRIMARY KEY AUTOINCREMENT,
    ts       INTEGER NOT NULL,
    kind     TEXT    NOT NULL,
    agent_id TEXT    NOT NULL,
    title    TEXT    NOT NULL,
    detail   TEXT    NOT NULL,
    status   TEXT    NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_activity_log_ts ON activity_log(ts DESC);
"#;

pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Pricing
// ---------------------------------------------------------------------------

/// Price per model. Token prices are USD per 1M tokens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModelPrice {
    pub input_per_m: f64,
    pub cached_input_per_m: f64,
    pub output_per_m: f64,
    pub per_image: f64,
}

/// Pricing table keyed by `provider/model`.
///
/// NOTE: default values are planning estimates; update them when provider
/// price sheets change. Unknown models use a conservative fallback price.
#[derive(Debug, Clone)]
pub struct Pricing {
    prices: BTreeMap<String, ModelPrice>,
    unknown: ModelPrice,
}

impl Default for Pricing {
    fn default() -> Self {
        let p = |i, cached_i, o, img| ModelPrice {
            input_per_m: i,
            cached_input_per_m: cached_i,
            output_per_m: o,
            per_image: img,
        };
        let prices = BTreeMap::from([
            ("openai/gpt-6-luna".into(), p(0.10, 0.05, 0.40, 0.0)),
            ("openai/gpt-6.1-terra".into(), p(1.25, 0.625, 5.00, 0.0)),
            ("openai/gpt-6.2-sol".into(), p(5.00, 2.50, 20.00, 0.0)),
            ("openai/gpt-image-2.5-sunburst".into(), p(0.0, 0.0, 0.0, 0.04)),
            ("openai/gpt-image-2.5-flare".into(), p(0.0, 0.0, 0.0, 0.04)),
            ("openai/gpt-image-2.6-sunburst".into(), p(0.0, 0.0, 0.0, 0.04)),
            ("openai/gpt-image-2.6-flare".into(), p(0.0, 0.0, 0.0, 0.04)),
            ("openai/gpt-image-2".into(), p(0.0, 0.0, 0.0, 0.04)),
            ("openai/gpt-image-1.5".into(), p(0.0, 0.0, 0.0, 0.03)),
            ("openai/gpt-image-1-mini".into(), p(0.0, 0.0, 0.0, 0.015)),
            ("openai/gpt-image-1".into(), p(0.0, 0.0, 0.0, 0.04)),
            ("gemini/gemini-2.5-flash-lite".into(), p(0.10, 0.025, 0.40, 0.0)),
            ("gemini/gemini-3.8-flash".into(), p(0.30, 0.075, 2.50, 0.0)),
            ("gemini/gemini-2.5-flash-image".into(), p(0.0, 0.0, 0.0, 0.039)),
        ]);
        Self {
            prices,
            unknown: p(5.00, 2.50, 20.00, 0.04),
        }
    }
}

impl Pricing {
    pub fn set(&mut self, model: impl Into<String>, price: ModelPrice) {
        self.prices.insert(model.into(), price);
    }

    pub fn price(&self, model: &str) -> ModelPrice {
        self.prices.get(model).copied().unwrap_or_else(|| {
            tracing::warn!(model, "no price configured; using conservative estimate");
            self.unknown
        })
    }

    pub fn cost(&self, model: &str, input_tokens: u64, output_tokens: u64, images: u64) -> f64 {
        self.cost_with_cache(model, input_tokens, 0, output_tokens, images)
    }

    pub fn cost_with_cache(
        &self,
        model: &str,
        input_tokens: u64,
        cached_tokens: u64,
        output_tokens: u64,
        images: u64,
    ) -> f64 {
        let p = self.price(model);
        let cached = cached_tokens.min(input_tokens);
        let uncached = input_tokens - cached;
        (uncached as f64 * p.input_per_m
            + cached as f64 * p.cached_input_per_m
            + output_tokens as f64 * p.output_per_m)
            / 1_000_000.0
            + images as f64 * p.per_image
    }
}

// ---------------------------------------------------------------------------
// Records
// ---------------------------------------------------------------------------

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

pub fn budget_level(fraction: f64, cfg: &BudgetConfig) -> BudgetLevel {
    if fraction >= 1.0 {
        BudgetLevel::Exhausted
    } else if fraction >= cfg.pause_threshold {
        BudgetLevel::Pause
    } else if fraction >= cfg.downgrade_threshold {
        BudgetLevel::Downgrade
    } else {
        BudgetLevel::Normal
    }
}

// ---------------------------------------------------------------------------
// Database
// ---------------------------------------------------------------------------

pub struct Database {
    conn: Connection,
    pricing: Pricing,
}

impl std::fmt::Debug for Database {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Database").finish_non_exhaustive()
    }
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|source| DbError::Io {
                path: parent.into(),
                source,
            })?;
        }
        Self::init(Connection::open(path)?)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "journal_mode", "WAL").ok(); // not supported in-memory; harmless
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.execute_batch(SCHEMA)?;
        ensure_cached_tokens_column(&conn)?;
        Ok(Self {
            conn,
            pricing: Pricing::default(),
        })
    }

    pub fn pricing(&self) -> &Pricing {
        &self.pricing
    }

    pub fn pricing_mut(&mut self) -> &mut Pricing {
        &mut self.pricing
    }

    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }

    /// Records usage at the current time, computing cost from the pricing table.
    pub fn record_usage(
        &self,
        model: &str,
        tier: &str,
        kind: &str,
        input_tokens: u64,
        output_tokens: u64,
        images: u64,
    ) -> Result<UsageRecord> {
        self.record_usage_with_cache(model, tier, kind, input_tokens, 0, output_tokens, images)
    }

    /// Records usage including prompt-cached input tokens, computing discounted cost.
    #[allow(clippy::too_many_arguments)]
    pub fn record_usage_with_cache(
        &self,
        model: &str,
        tier: &str,
        kind: &str,
        input_tokens: u64,
        cached_tokens: u64,
        output_tokens: u64,
        images: u64,
    ) -> Result<UsageRecord> {
        let provider = model
            .split_once('/')
            .map(|(p, _)| p)
            .unwrap_or(model)
            .to_string();
        let rec = UsageRecord {
            ts: now_unix(),
            provider,
            model: model.to_string(),
            tier: tier.to_string(),
            kind: kind.to_string(),
            input_tokens,
            cached_tokens,
            output_tokens,
            images,
            cost_usd: self.pricing.cost_with_cache(
                model,
                input_tokens,
                cached_tokens,
                output_tokens,
                images,
            ),
        };
        self.insert_usage(&rec)?;
        Ok(rec)
    }

    /// Inserts a pre-built record (explicit timestamp/cost; used by imports and tests).
    pub fn insert_usage(&self, r: &UsageRecord) -> Result<()> {
        self.conn.execute(
            "INSERT INTO api_usage (ts, provider, model, tier, kind, input_tokens, cached_tokens, output_tokens, images, cost_usd)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                r.ts, r.provider, r.model, r.tier, r.kind,
                r.input_tokens as i64, r.cached_tokens as i64, r.output_tokens as i64, r.images as i64, r.cost_usd
            ],
        )?;
        Ok(())
    }

    pub fn recent_usage(&self, limit: u32) -> Result<Vec<UsageRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT ts, provider, model, tier, kind, input_tokens, cached_tokens, output_tokens, images, cost_usd
             FROM api_usage ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit], |r| {
            Ok(UsageRecord {
                ts: r.get(0)?,
                provider: r.get(1)?,
                model: r.get(2)?,
                tier: r.get(3)?,
                kind: r.get(4)?,
                input_tokens: r.get::<_, i64>(5)? as u64,
                cached_tokens: r.get::<_, i64>(6)? as u64,
                output_tokens: r.get::<_, i64>(7)? as u64,
                images: r.get::<_, i64>(8)? as u64,
                cost_usd: r.get(9)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// `YYYY-MM` (UTC) for a unix timestamp.
    pub fn month_of(&self, ts: i64) -> Result<String> {
        Ok(self
            .conn
            .query_row("SELECT strftime('%Y-%m', ?1, 'unixepoch')", [ts], |r| {
                r.get(0)
            })?)
    }

    /// Total spend for `provider` in the month (`YYYY-MM`, UTC).
    pub fn monthly_spend(&self, provider: &str, month: &str) -> Result<f64> {
        Ok(self.conn.query_row(
            "SELECT COALESCE(SUM(cost_usd), 0) FROM api_usage
             WHERE provider = ?1 AND strftime('%Y-%m', ts, 'unixepoch') = ?2",
            params![provider, month],
            |r| r.get(0),
        )?)
    }

    /// Budget status for `provider` in the month containing `at` (unix seconds).
    pub fn budget_status_at(
        &self,
        provider: &str,
        cfg: &BudgetConfig,
        at: i64,
    ) -> Result<BudgetStatus> {
        let month = self.month_of(at)?;
        let spent = self.monthly_spend(provider, &month)?;
        let cap = cfg.monthly_usd.get(provider).copied().filter(|c| *c > 0.0);
        let fraction = cap.map(|c| spent / c).unwrap_or(0.0);
        Ok(BudgetStatus {
            provider: provider.to_string(),
            month,
            spent_usd: spent,
            cap_usd: cap,
            fraction,
            level: budget_level(fraction, cfg),
        })
    }

    pub fn budget_status(&self, provider: &str, cfg: &BudgetConfig) -> Result<BudgetStatus> {
        self.budget_status_at(provider, cfg, now_unix())
    }

    // --- messages -----------------------------------------------------------

    pub fn insert_message(
        &self,
        conversation_id: &str,
        role: &str,
        content: &str,
        model: Option<&str>,
        agent: Option<&str>,
        cost_usd: f64,
    ) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO messages (ts, conversation_id, role, content, model, agent, cost_usd)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                now_unix(),
                conversation_id,
                role,
                content,
                model,
                agent,
                cost_usd
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn conversation(&self, conversation_id: &str) -> Result<Vec<StoredMessage>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, ts, conversation_id, role, content, model, agent, cost_usd
             FROM messages WHERE conversation_id = ?1 ORDER BY id",
        )?;
        let rows = stmt.query_map([conversation_id], |r| {
            Ok(StoredMessage {
                id: r.get(0)?,
                ts: r.get(1)?,
                conversation_id: r.get(2)?,
                role: r.get(3)?,
                content: r.get(4)?,
                model: r.get(5)?,
                agent: r.get(6)?,
                cost_usd: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn message_count(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT COUNT(*) FROM messages", [], |r| r.get(0))
            .optional()?
            .unwrap_or(0))
    }
}

fn ensure_cached_tokens_column(conn: &Connection) -> Result<()> {
    let mut stmt = conn.prepare("PRAGMA table_info(api_usage)")?;
    let cols = stmt.query_map([], |r| r.get::<_, String>(1))?;
    let mut has_cached = false;
    for col in cols {
        if col? == "cached_tokens" {
            has_cached = true;
            break;
        }
    }
    if !has_cached {
        conn.execute(
            "ALTER TABLE api_usage ADD COLUMN cached_tokens INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    // 2026-12-15T00:00:00Z and 2026-11-15T00:00:00Z
    const DEC: i64 = 1_797_292_800;
    const NOV: i64 = 1_794_700_800;

    fn usage(ts: i64, provider: &str, cost: f64) -> UsageRecord {
        UsageRecord {
            ts,
            provider: provider.into(),
            model: format!("{provider}/m"),
            tier: "primary".into(),
            kind: "chat".into(),
            input_tokens: 0,
            cached_tokens: 0,
            output_tokens: 0,
            images: 0,
            cost_usd: cost,
        }
    }

    #[test]
    fn cost_calculation() {
        let p = Pricing::default();
        let c = p.cost("openai/gpt-6.1-terra", 1_000_000, 100_000, 0);
        assert!((c - (1.25 + 0.5)).abs() < 1e-9);
        assert!((p.cost("openai/gpt-image-1", 0, 0, 3) - 0.12).abs() < 1e-9);
        assert_eq!(p.price("x/unknown"), p.unknown);
    }

    #[test]
    fn cost_calculation_with_cached_tokens() {
        let p = Pricing::default();
        // 1M input tokens, 800k cached (0.625/M) + 200k uncached (1.25/M) = 0.50 + 0.25 = 0.75
        let c = p.cost_with_cache("openai/gpt-6.1-terra", 1_000_000, 800_000, 0, 0);
        assert!((c - 0.75).abs() < 1e-9);
        // Clamp cached_tokens > input_tokens safely without underflow.
        let clamped = p.cost_with_cache("gemini/gemini-3.8-flash", 1_000_000, 2_000_000, 0, 0);
        assert!((clamped - 0.075).abs() < 1e-9);
    }

    #[test]
    fn record_and_read_usage_with_cached_tokens() {
        let db = Database::open_in_memory().unwrap();
        let r = db
            .record_usage_with_cache(
                "openai/gpt-6.1-terra",
                "primary",
                "chat",
                1_000_000,
                500_000,
                0,
                0,
            )
            .unwrap();
        assert_eq!(r.cached_tokens, 500_000);
        assert!((r.cost_usd - (0.625 + 0.3125)).abs() < 1e-9);
        let recent = db.recent_usage(10).unwrap();
        assert_eq!(recent, vec![r]);
    }

    #[test]
    fn migrates_legacy_api_usage_table_without_cached_tokens() {
        let d = TempDir::new().unwrap();
        let path = d.path().join("legacy.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE api_usage (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    ts INTEGER NOT NULL,
                    provider TEXT NOT NULL,
                    model TEXT NOT NULL,
                    tier TEXT NOT NULL,
                    kind TEXT NOT NULL,
                    input_tokens INTEGER NOT NULL DEFAULT 0,
                    output_tokens INTEGER NOT NULL DEFAULT 0,
                    images INTEGER NOT NULL DEFAULT 0,
                    cost_usd REAL NOT NULL DEFAULT 0
                );",
            )
            .unwrap();
        }
        let db = Database::open(&path).unwrap();
        let rec = db
            .record_usage_with_cache("gemini/gemini-3.8-flash", "fallback", "chat", 1000, 400, 100, 0)
            .unwrap();
        assert_eq!(rec.cached_tokens, 400);
        assert_eq!(db.recent_usage(5).unwrap(), vec![rec]);
    }

    #[test]
    fn record_and_read_usage() {
        let db = Database::open_in_memory().unwrap();
        let r = db
            .record_usage("gemini/gemini-3.8-flash", "fallback", "chat", 1000, 500, 0)
            .unwrap();
        assert_eq!(r.provider, "gemini");
        let recent = db.recent_usage(10).unwrap();
        assert_eq!(recent, vec![r]);
    }

    #[test]
    fn monthly_spend_filters_by_provider_and_month() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.month_of(DEC).unwrap(), "2026-12");
        db.insert_usage(&usage(DEC, "openai", 10.0)).unwrap();
        db.insert_usage(&usage(DEC + 60, "openai", 5.5)).unwrap();
        db.insert_usage(&usage(NOV, "openai", 100.0)).unwrap();
        db.insert_usage(&usage(DEC, "gemini", 2.0)).unwrap();
        assert!((db.monthly_spend("openai", "2026-12").unwrap() - 15.5).abs() < 1e-9);
        assert!((db.monthly_spend("gemini", "2026-12").unwrap() - 2.0).abs() < 1e-9);
        assert_eq!(db.monthly_spend("openai", "2026-10").unwrap(), 0.0);
    }

    #[test]
    fn budget_levels_follow_thresholds() {
        let cfg = BudgetConfig::default(); // openai $40, gemini $10
        let db = Database::open_in_memory().unwrap();
        let level = |db: &Database, p: &str| db.budget_status_at(p, &cfg, DEC).unwrap().level;

        assert_eq!(level(&db, "openai"), BudgetLevel::Normal);
        db.insert_usage(&usage(DEC, "openai", 29.0)).unwrap(); // 72.5%
        assert_eq!(level(&db, "openai"), BudgetLevel::Normal);
        db.insert_usage(&usage(DEC, "openai", 1.0)).unwrap(); // 75%
        assert_eq!(level(&db, "openai"), BudgetLevel::Downgrade);
        db.insert_usage(&usage(DEC, "openai", 6.0)).unwrap(); // 90%
        assert_eq!(level(&db, "openai"), BudgetLevel::Pause);
        db.insert_usage(&usage(DEC, "openai", 4.0)).unwrap(); // 100%
        let s = db.budget_status_at("openai", &cfg, DEC).unwrap();
        assert_eq!(s.level, BudgetLevel::Exhausted);
        assert_eq!(s.cap_usd, Some(40.0));
        assert!((s.fraction - 1.0).abs() < 1e-9);
        assert!((s.percentage() - 100.0).abs() < 1e-9);

        db.insert_usage(&usage(DEC, "gemini", 8.0)).unwrap(); // 80% of $10
        let gs = db.budget_status_at("gemini", &cfg, DEC).unwrap();
        assert_eq!(gs.level, BudgetLevel::Downgrade);
        assert!((gs.percentage() - 80.0).abs() < 1e-9);
        // Next month resets.
        assert_eq!(
            db.budget_status_at("openai", &cfg, DEC + 31 * 86_400)
                .unwrap()
                .level,
            BudgetLevel::Normal
        );
    }

    #[test]
    fn uncapped_provider_is_always_normal() {
        let db = Database::open_in_memory().unwrap();
        db.insert_usage(&usage(DEC, "local", 1e6)).unwrap();
        let s = db
            .budget_status_at("local", &BudgetConfig::default(), DEC)
            .unwrap();
        assert_eq!((s.cap_usd, s.level), (None, BudgetLevel::Normal));
    }

    #[test]
    fn messages_roundtrip_and_persist_on_disk() {
        let d = TempDir::new().unwrap();
        let path = d.path().join("sub/nexus.db");
        {
            let db = Database::open(&path).unwrap();
            db.insert_message("c1", "user", "hi", None, Some("pixel-gen-style"), 0.0)
                .unwrap();
            db.insert_message(
                "c1",
                "assistant",
                "hello",
                Some("openai/gpt-6.1-terra"),
                None,
                0.01,
            )
            .unwrap();
            db.insert_message("c2", "user", "other", None, None, 0.0)
                .unwrap();
        }
        let db = Database::open(&path).unwrap();
        let conv = db.conversation("c1").unwrap();
        assert_eq!(conv.len(), 2);
        assert_eq!(conv[0].agent.as_deref(), Some("pixel-gen-style"));
        assert_eq!(conv[1].model.as_deref(), Some("openai/gpt-6.1-terra"));
        assert_eq!(db.message_count().unwrap(), 3);
    }
}
