//! Opt-in native RANDOM.ORG provider. Reuse one client per process (and share the
//! originating IP's quota responsibly). No contact detail is embedded in the library.
use crate::*;
use reqwest::{Client, StatusCode};
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

const ENDPOINT: &str = "https://www.random.org";
const BACKOFF: Duration = Duration::from_secs(600);
const QUOTA_INTERVAL: Duration = Duration::from_secs(900);
const TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum RandomPolicy {
    /// Prefer atmospheric randomness. Label any fallback honestly as crypto.
    #[default]
    PreferRandomOrg,
    /// Return an error rather than use pseudorandom fallback.
    TrueRandomOnly,
}
#[derive(Default)]
struct Quota {
    remaining: Option<i64>,
    checked_at: Option<Instant>,
    blocked_until: Option<Instant>,
}

impl Quota {
    fn blocked(&self, now: Instant) -> bool {
        self.blocked_until.is_some_and(|t| t > now)
    }
    fn needs_check(&self, now: Instant, estimated: i64) -> bool {
        self.remaining.is_none_or(|n| n < estimated)
            || self
                .checked_at
                .is_none_or(|t| now.duration_since(t) >= QUOTA_INTERVAL)
    }
}
fn estimated_bits(count: u32, sides: u32) -> i64 {
    i64::from(count) * i64::from(u32::BITS - (sides - 1).leading_zeros())
}
fn response_limit(count: u32) -> usize {
    count as usize * 12 + 16
}

/// One reusable native HTTP client; serializes requests and caches quota per client.
pub struct RandomOrgClient {
    client: Client,
    base: String,
    quota: Mutex<Quota>,
}
impl RandomOrgClient {
    /// Configure an operator-approved support contact for RANDOM.ORG's User-Agent.
    /// The contact is sent to RANDOM.ORG, never stored in roll results.
    pub fn new(contact: &str) -> Result<Self> {
        let contact = contact.trim();
        if contact.is_empty()
            || contact.len() > 254
            || !contact.is_ascii()
            || contact.contains(char::is_whitespace)
            || contact.split('@').count() != 2
            || contact.starts_with('@')
            || contact.ends_with('@')
        {
            return Err(RollError(
                "Configure a public operator contact email for RANDOM.ORG".into(),
            ));
        }
        let client = Client::builder()
            .user_agent(format!(
                "Rollz-Core/{} ({contact})",
                env!("CARGO_PKG_VERSION")
            ))
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(TIMEOUT)
            .build()
            .map_err(http_error)?;
        Ok(Self {
            client,
            base: ENDPOINT.to_owned(),
            quota: Mutex::new(Quota::default()),
        })
    }
    #[cfg(test)]
    fn with_endpoint(base: &str) -> Self {
        Self {
            client: Client::builder()
                .no_proxy()
                .timeout(Duration::from_secs(3))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .unwrap(),
            base: base.to_owned(),
            quota: Mutex::new(Quota::default()),
        }
    }
    async fn get_text(
        &self,
        path: &str,
        params: &[(&str, String)],
        max_bytes: usize,
    ) -> Result<String> {
        let mut response = self
            .client
            .get(format!("{}{path}", self.base))
            .query(params)
            .send()
            .await
            .map_err(http_error)?;
        if response.status() != StatusCode::OK {
            return Err(RollError(format!(
                "RANDOM.ORG returned HTTP {}",
                response.status().as_u16()
            )));
        }
        if response
            .content_length()
            .is_some_and(|n| n > max_bytes as u64)
        {
            return Err(RollError("RANDOM.ORG response exceeded size limit".into()));
        }
        let mut data = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(http_error)? {
            if data.len().saturating_add(chunk.len()) > max_bytes {
                return Err(RollError("RANDOM.ORG response exceeded size limit".into()));
            }
            data.extend_from_slice(&chunk);
        }
        String::from_utf8(data).map_err(|_| RollError("RANDOM.ORG returned invalid text".into()))
    }
    async fn fetch_real(&self, count: u32, sides: u32) -> Result<Vec<u32>> {
        if count > 10_000 || sides > 1_000_000_000 {
            return Err(RollError(
                "Dice dimensions exceed RANDOM.ORG integer API limits".into(),
            ));
        }
        // Hold the mutex across all network calls: one outstanding request only.
        let mut quota = self.quota.lock().await;
        let now = Instant::now();
        if quota.blocked(now) {
            return Err(RollError(
                "RANDOM.ORG temporarily backed off after failure or exhausted quota".into(),
            ));
        }
        // Estimate quota conservatively using ceil(log2(sides)); refresh periodically.
        let estimated = estimated_bits(count, sides);
        let must_check = quota.needs_check(now, estimated);
        let answer = async {
            if must_check {
                let text = self
                    .get_text("/quota/", &[("format", "plain".into())], 128)
                    .await?;
                let n = text
                    .trim()
                    .parse::<i64>()
                    .map_err(|_| RollError("RANDOM.ORG quota response was invalid".into()))?;
                quota.remaining = Some(n);
                quota.checked_at = Some(Instant::now());
                if n < 0 {
                    return Err(RollError("RANDOM.ORG quota exhausted".into()));
                }
            }
            let response = self
                .get_text(
                    "/integers/",
                    &[
                        ("num", count.to_string()),
                        ("min", "1".into()),
                        ("max", sides.to_string()),
                        ("col", "1".into()),
                        ("base", "10".into()),
                        ("format", "plain".into()),
                        ("rnd", "new".into()),
                    ],
                    response_limit(count),
                )
                .await?;
            let numbers = response
                .split_whitespace()
                .map(|value| {
                    value
                        .parse::<u32>()
                        .map_err(|_| RollError("RANDOM.ORG returned invalid integers".into()))
                })
                .collect::<Result<Vec<_>>>()?;
            if numbers.len() != count as usize || numbers.iter().any(|n| *n == 0 || *n > sides) {
                return Err(RollError("RANDOM.ORG returned invalid dice".into()));
            }
            quota.remaining = quota.remaining.map(|n| n.saturating_sub(estimated));
            quota.blocked_until = None;
            Ok(numbers)
        }
        .await;
        if answer.is_err() {
            quota.blocked_until = Some(Instant::now() + BACKOFF);
            quota.remaining = None;
        }
        answer
    }
    pub async fn draw(&self, count: u32, sides: u32, policy: RandomPolicy) -> Result<DrawBatch> {
        if !(1..=10_001).contains(&count) || sides == 0 {
            return Err(RollError("Invalid draw dimensions".into()));
        }
        match self.fetch_real(count, sides).await {
            Ok(numbers) => Ok(DrawBatch {
                numbers,
                source: RandomSource::Randomorg,
            }),
            Err(_err) if policy == RandomPolicy::PreferRandomOrg => Ok(DrawBatch {
                numbers: crypto_draw(count, sides)?,
                source: RandomSource::Crypto,
            }),
            Err(err) => Err(err),
        }
    }
    pub async fn roll(
        &self,
        input: &str,
        mode: RollMode,
        limits: &RollLimits,
        policy: RandomPolicy,
    ) -> Result<RollBatch> {
        execute_roll_with_source(input, mode, limits, |_, count, sides| {
            self.draw(count, sides, policy)
        })
        .await
    }
}
fn http_error(err: reqwest::Error) -> RollError {
    RollError(format!("RANDOM.ORG request failed: {err}"))
}

#[cfg(test)]
mod tests;
