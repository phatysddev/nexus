tokio::task_local! {pub(crate) static EPHEMERAL:bool;}
use super::sqlite::*;
use crate::config::BudgetConfig;
use chrono::{Datelike, NaiveDate, TimeZone, Utc};
use rusqlite::{OptionalExtension, params};

/// Returns `(cycle_start_unix, "YYYY-MM")` for the UTC billing cycle containing `at`.
pub fn billing_cycle_start_unix(at: i64, billing_cycle_day: u8) -> (i64, String) {
    let day = billing_cycle_day.clamp(1, 28) as u32;
    let Some(dt) = Utc.timestamp_opt(at, 0).single() else {
        return (at, "1970-01".to_string());
    };
    let (year, month) = if dt.day() >= day {
        (dt.year(), dt.month())
    } else if dt.month() == 1 {
        (dt.year() - 1, 12)
    } else {
        (dt.year(), dt.month() - 1)
    };
    let start_ts = NaiveDate::from_ymd_opt(year, month, day)
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .map(|naive| naive.and_utc().timestamp())
        .unwrap_or(at);
    (start_ts, format!("{year:04}-{month:02}"))
}

pub fn budget_level(fraction: f64, cfg: &BudgetConfig) -> BudgetLevel {
    if !cfg.enabled {
        return BudgetLevel::Normal;
    }
    let pause = f64::from(cfg.pause_background_at_percent.clamp(1, 100)) / 100.0;
    let downgrade = f64::from(cfg.downgrade_at_percent.clamp(1, 99)) / 100.0;
    if fraction >= 1.0 {
        BudgetLevel::Exhausted
    } else if fraction >= pause {
        BudgetLevel::Pause
    } else if fraction >= downgrade {
        BudgetLevel::Downgrade
    } else {
        BudgetLevel::Normal
    }
}

impl Database {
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
        if !EPHEMERAL.try_with(|flag| *flag).unwrap_or(false) {
            self.insert_usage(&rec)?;
        }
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
    pub(crate) fn usage_totals(
        &self,
        since: i64,
        until: i64,
    ) -> Result<Vec<crate::domain::usage::ProviderUsageTotals>> {
        let mut stmt = self.conn.prepare(
            "SELECT provider, SUM(input_tokens), SUM(cached_tokens), SUM(output_tokens),
                    SUM(images), SUM(cost_usd)
             FROM api_usage WHERE ts BETWEEN ?1 AND ?2
             GROUP BY provider ORDER BY provider",
        )?;
        let rows = stmt.query_map(params![since, until], |row| {
            let provider: String = row.get(0)?;
            Ok(crate::domain::usage::ProviderUsageTotals {
                provider: crate::redact::redact(&provider).into_owned(),
                input_tokens: row.get::<_, i64>(1)? as u64,
                cached_tokens: row.get::<_, i64>(2)? as u64,
                output_tokens: row.get::<_, i64>(3)? as u64,
                images: row.get::<_, i64>(4)? as u64,
                cost_usd: row.get(5)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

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

    /// Total spend for `provider` within `[since_ts, until_ts]` (inclusive, unix seconds).
    pub fn spend_since(&self, provider: &str, since_ts: i64, until_ts: i64) -> Result<f64> {
        Ok(self.conn.query_row(
            "SELECT COALESCE(SUM(cost_usd), 0) FROM api_usage
             WHERE provider = ?1 AND ts >= ?2 AND ts <= ?3",
            params![provider, since_ts, until_ts],
            |r| r.get(0),
        )?)
    }

    /// Budget status for `provider` in the active billing cycle containing `at` (unix seconds).
    pub fn budget_status_at(
        &self,
        provider: &str,
        cfg: &BudgetConfig,
        at: i64,
    ) -> Result<BudgetStatus> {
        let (cycle_start, month) = billing_cycle_start_unix(at, cfg.billing_cycle_day);
        let spent = self.spend_since(provider, cycle_start, at)?;
        let cap = cfg
            .monthly_usd
            .get(provider)
            .copied()
            .filter(|c| c.is_finite() && *c > 0.0);
        let fraction = cap.map(|c| spent / c).unwrap_or(0.0);
        let level = if cfg.enabled && cap.is_some() {
            budget_level(fraction, cfg)
        } else {
            BudgetLevel::Normal
        };
        Ok(BudgetStatus {
            provider: provider.to_string(),
            month,
            spent_usd: spent,
            cap_usd: cap,
            fraction,
            level,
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

use std::collections::BTreeMap;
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
            (
                "openai/text-embedding-3-small".into(),
                p(0.02, 0.02, 0.0, 0.0),
            ),
            (
                "openai/text-embedding-3-large".into(),
                p(0.13, 0.13, 0.0, 0.0),
            ),
            (
                "openai/text-embedding-ada-002".into(),
                p(0.10, 0.10, 0.0, 0.0),
            ),
            (
                "openai/gpt-image-2.5-sunburst".into(),
                p(0.0, 0.0, 0.0, 0.04),
            ),
            ("openai/gpt-image-2.5-flare".into(), p(0.0, 0.0, 0.0, 0.04)),
            (
                "openai/gpt-image-2.6-sunburst".into(),
                p(0.0, 0.0, 0.0, 0.04),
            ),
            ("openai/gpt-image-2.6-flare".into(), p(0.0, 0.0, 0.0, 0.04)),
            ("openai/gpt-image-2".into(), p(0.0, 0.0, 0.0, 0.04)),
            ("openai/gpt-image-1.5".into(), p(0.0, 0.0, 0.0, 0.03)),
            ("openai/gpt-image-1-mini".into(), p(0.0, 0.0, 0.0, 0.015)),
            ("openai/gpt-image-1".into(), p(0.0, 0.0, 0.0, 0.04)),
            (
                "gemini/gemini-2.5-flash-lite".into(),
                p(0.10, 0.025, 0.40, 0.0),
            ),
            ("gemini/gemini-3.8-flash".into(), p(0.30, 0.075, 2.50, 0.0)),
            ("gemini/gemini-decision-1".into(), p(0.10, 0.10, 0.0, 0.0)),
            ("gemini/gemini-decision-2".into(), p(0.10, 0.10, 0.0, 0.0)),
            (
                "gemini/text-embedding-004".into(),
                p(0.025, 0.025, 0.0, 0.0),
            ),
            (
                "gemini/gemini-embedding-001".into(),
                p(0.15, 0.15, 0.0, 0.0),
            ),
            (
                "gemini/gemini-2.5-flash-image".into(),
                p(0.0, 0.0, 0.0, 0.039),
            ),
            (
                "anthropic/claude-sonnet-4-20250514".into(),
                p(3.00, 0.30, 15.00, 0.0),
            ),
            (
                "anthropic/claude-3-7-sonnet-latest".into(),
                p(3.00, 0.30, 15.00, 0.0),
            ),
            (
                "anthropic/claude-3-5-sonnet-latest".into(),
                p(3.00, 0.30, 15.00, 0.0),
            ),
            (
                "anthropic/claude-3-5-haiku-latest".into(),
                p(0.80, 0.08, 4.00, 0.0),
            ),
            (
                "anthropic/claude-opus-4-20250514".into(),
                p(15.00, 1.50, 75.00, 0.0),
            ),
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

    pub(crate) fn known_image_cost(&self, model: &str, count: u8) -> Option<f64> {
        let price = self.prices.get(model)?.per_image;
        (price > 0.0).then_some(price * f64::from(count))
    }

    pub fn price(&self, model: &str) -> ModelPrice {
        if model.starts_with("ollama/") {
            return ModelPrice {
                input_per_m: 0.0,
                cached_input_per_m: 0.0,
                output_per_m: 0.0,
                per_image: 0.0,
            };
        }
        self.prices.get(model).copied().unwrap_or_else(|| {
            tracing::warn!(model=%crate::redact::redact(model), "no price configured; using conservative estimate");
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
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cost_calculation() {
        let p = Pricing::default();
        let c = p.cost("openai/gpt-6.1-terra", 1_000_000, 100_000, 0);
        assert!((c - (1.25 + 0.5)).abs() < 1e-9);
        assert!((p.cost("openai/gpt-image-1", 0, 0, 3) - 0.12).abs() < 1e-9);
        assert_eq!(p.price("x/unknown"), p.unknown);
    }
}
