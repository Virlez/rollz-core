//! Rollz tabletop engine, shared by native and WebAssembly consumers.
mod engine;
mod parser;
#[cfg(all(feature = "random-org", not(target_arch = "wasm32")))]
mod random_org;
#[cfg(all(feature = "random-org", not(target_arch = "wasm32")))]
pub use random_org::{RandomOrgClient, RandomPolicy};
#[cfg(target_arch = "wasm32")]
mod wasm;

pub use engine::{
    evaluate_tokens, execute_roll, execute_roll_indexed, execute_roll_with_limits,
    execute_roll_with_source, prepare_roll,
};
pub use parser::{describe_formula, parse_formula, parse_roll_request, validate_request};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RollMode {
    pub advantage_mode: AdvantageMode,
    pub success_mode: bool,
}
impl RollMode {
    pub fn normalized(mut self) -> Self {
        if self.success_mode {
            self.advantage_mode = AdvantageMode::None;
        }
        self
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AdvantageMode {
    #[default]
    None,
    Advantage,
    Disadvantage,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RollError(pub String);
impl std::fmt::Display for RollError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for RollError {}
pub type Result<T> = std::result::Result<T, RollError>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "lowercase",
    rename_all_fields = "camelCase"
)]
pub enum Token {
    Dice {
        count: i32,
        sides: u32,
        raw: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        success_threshold: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        reroll_at_or_below: Option<u32>,
    },
    Modifier {
        value: i64,
        raw: String,
    },
}
impl Token {
    fn advanced(&self) -> bool {
        matches!(
            self,
            Self::Dice {
                success_threshold: Some(_),
                ..
            } | Self::Dice {
                reroll_at_or_below: Some(_),
                ..
            }
        )
    }
    fn raw(&self) -> &str {
        match self {
            Self::Dice { raw, .. } | Self::Modifier { raw, .. } => raw,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedFormula {
    pub formula: String,
    pub tokens: Vec<Token>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RollRequest {
    pub repeat_count: u32,
    pub formulas: Vec<ParsedFormula>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RollLimits {
    pub max_repeat_count: u32,
    pub max_formulas_per_request: usize,
    pub max_dice_per_formula: u32,
    pub max_input_length: usize,
}
impl Default for RollLimits {
    fn default() -> Self {
        Self {
            max_repeat_count: 20,
            max_formulas_per_request: 10,
            max_dice_per_formula: 100,
            max_input_length: 500,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TokenResult {
    pub final_rolls: Vec<u32>,
    pub original_rolls: Vec<u32>,
    pub reroll_mask: Vec<bool>,
    pub success_matches: Vec<bool>,
    pub success_count: u32,
    pub bonus_rolls: Vec<u32>,
    pub ignored: bool,
    pub subtotal: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub advantage_pair: Option<[u32; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kept_first: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discarded_first: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rest_drawn: Option<Vec<u32>>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TotalKind {
    Total,
    Successes,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RollResult {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub random_source: Option<RandomSource>,
    pub total: i64,
    pub tokens: Vec<Token>,
    pub token_results: Vec<Option<TokenResult>>,
    pub advantage_mode: AdvantageMode,
    pub success_mode: bool,
    pub total_kind: TotalKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub critical_failure: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub success_bonus_count: Option<u32>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RollExecution {
    pub formula: String,
    pub result: RollResult,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RollBatch {
    pub input: String,
    pub request: RollRequest,
    pub mode: RollMode,
    pub executions: Vec<RollExecution>,
}

/// Source actually used to generate a draw. Crypto is retained when a formula
/// uses both providers, matching the PWA fallback indicator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RandomSource {
    Randomorg,
    Crypto,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawBatch {
    pub numbers: Vec<u32>,
    pub source: RandomSource,
}

/// Cryptographic local roll with explicit source metadata.
#[cfg(not(target_arch = "wasm32"))]
pub async fn execute_crypto(input: &str, mode: RollMode, limits: &RollLimits) -> Result<RollBatch> {
    execute_roll_with_source(input, mode, limits, |_, count, sides| {
        std::future::ready(crypto_draw(count, sides).map(|numbers| DrawBatch {
            numbers,
            source: RandomSource::Crypto,
        }))
    })
    .await
}

/// Cryptographic system RNG. `execute_roll(input, mode, |n,s| ready(crypto_draw(n,s)))`
/// performs rolling locally; callers may supply RANDOM.ORG or any validated source instead.
#[cfg(not(target_arch = "wasm32"))]
pub fn crypto_draw(count: u32, sides: u32) -> Result<Vec<u32>> {
    crypto_draw_with(count, sides, || {
        let mut bytes = [0u8; 4];
        getrandom::fill(&mut bytes).map_err(|e| RollError(e.to_string()))?;
        Ok(u32::from_ne_bytes(bytes))
    })
}

// A deterministic entropy seam makes rejection boundaries testable without relying
// on astronomically unlikely samples from the OS. The public API still uses getrandom.
#[cfg(not(target_arch = "wasm32"))]
fn crypto_draw_with(
    count: u32,
    sides: u32,
    mut next: impl FnMut() -> Result<u32>,
) -> Result<Vec<u32>> {
    if !(1..=10_001).contains(&count) || sides == 0 {
        return Err(RollError("Invalid draw dimensions".into()));
    }
    let range = u64::from(u32::MAX) + 1;
    let limit = range / u64::from(sides) * u64::from(sides);
    let mut result = Vec::with_capacity(count as usize);
    while result.len() < count as usize {
        let v = u64::from(next()?);
        if v < limit {
            result.push((v % u64::from(sides) + 1) as u32);
        }
    }
    Ok(result)
}

#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod crypto_tests {
    use super::*;
    fn sampled(count: u32, sides: u32, words: Vec<u32>) -> Result<Vec<u32>> {
        let mut words = words.into_iter();
        crypto_draw_with(count, sides, || {
            words
                .next()
                .ok_or_else(|| RollError("test entropy exhausted".into()))
        })
    }
    #[test]
    fn rejects_the_exact_upper_boundary_and_preserves_uniform_mapping() {
        // Largest multiple of 6 in the 32-bit space is 4294967292; values at
        // that boundary and above must be discarded, not reduced modulo 6.
        assert_eq!(
            sampled(3, 6, vec![4_294_967_292, 4_294_967_295, 0, 5, 6]).unwrap(),
            vec![1, 6, 1]
        );
        assert_eq!(sampled(2, 2, vec![u32::MAX, 0]).unwrap(), vec![2, 1]);
        assert_eq!(
            sampled(1, u32::MAX, vec![u32::MAX, u32::MAX - 1]).unwrap(),
            vec![u32::MAX]
        );
        assert_eq!(sampled(1, 1, vec![u32::MAX]).unwrap(), vec![1]);
    }
    #[test]
    fn rejects_invalid_dimensions_without_entropy_and_propagates_provider_error() {
        for (c, s) in [(0, 6), (10_002, 6), (1, 0)] {
            assert!(crypto_draw_with(c, s, || panic!("must never draw")).is_err());
        }
        let err =
            crypto_draw_with(1, 6, || Err(RollError("entropy unavailable".into()))).unwrap_err();
        assert_eq!(err.to_string(), "entropy unavailable");
        assert_eq!(crypto_draw_with(10_001, 1, || Ok(0)).unwrap().len(), 10_001);
    }
}
