use crate::*;
use regex::Regex;
use std::sync::LazyLock;
static TOKEN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)([+-]?)([0-9]*)d([0-9]+)((?:(?:>=[0-9]+)|(?:R[0-9]+))*)|([+-]?[0-9]+)")
        .unwrap()
});
static SUFFIX_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(>=)([0-9]+)|(R)([0-9]+)").unwrap());
static REPEAT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^([0-9]+)x\s*(.+)$").unwrap());
const MAX_SAFE: i64 = 9_007_199_254_740_991;
pub fn parse_formula(formula: &str) -> Result<Vec<Token>> {
    let text: String = formula
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{feff}')
        .collect();
    let invalid = || RollError("Formula is not recognized.".into());
    let mut cursor = 0;
    let mut out = Vec::new();
    for cap in TOKEN_RE.captures_iter(&text) {
        let m = cap.get(0).ok_or_else(invalid)?;
        if m.start() != cursor {
            return Err(invalid());
        }
        let raw = m.as_str().to_string();
        if let Some(sides) = cap.get(3) {
            let sides: u32 = sides.as_str().parse().map_err(|_| invalid())?;
            let count_str = cap.get(2).ok_or_else(invalid)?.as_str();
            let count = if count_str.is_empty() {
                1
            } else {
                count_str.parse::<i32>().map_err(|_| invalid())?
            };
            if sides == 0 || count <= 0 {
                return Err(invalid());
            }
            let count = if &cap[1] == "-" { -count } else { count };
            let (mut success_threshold, mut reroll_at_or_below) = (None, None);
            let suffix = &cap[4];
            let mut end = 0;
            for s in SUFFIX_RE.captures_iter(suffix) {
                let a = s.get(0).ok_or_else(invalid)?;
                if a.start() != end {
                    return Err(invalid());
                }
                if let Some(v) = s.get(2) {
                    let v = v.as_str().parse::<u32>().map_err(|_| invalid())?;
                    if v == 0 || success_threshold.replace(v).is_some() {
                        return Err(invalid());
                    }
                } else if let Some(v) = s.get(4) {
                    let v = v.as_str().parse::<u32>().map_err(|_| invalid())?;
                    if v == 0 || v > sides || reroll_at_or_below.replace(v).is_some() {
                        return Err(invalid());
                    }
                }
                end = a.end();
            }
            if end != suffix.len() {
                return Err(invalid());
            }
            out.push(Token::Dice {
                count,
                sides,
                raw,
                success_threshold,
                reroll_at_or_below,
            });
        } else {
            let value = raw.parse::<i64>().map_err(|_| invalid())?;
            if !(-MAX_SAFE..=MAX_SAFE).contains(&value) {
                return Err(invalid());
            }
            out.push(Token::Modifier { value, raw });
        }
        cursor = m.end();
    }
    if cursor != text.len() || !out.iter().any(|t| matches!(t, Token::Dice { .. })) {
        return Err(invalid());
    }
    Ok(out)
}
pub fn parse_roll_request(input: &str) -> Result<RollRequest> {
    let raw = input.trim();
    let (repeat_count, formula_input) = if let Some(c) = REPEAT_RE.captures(raw) {
        let n = c[1]
            .parse::<u32>()
            .map_err(|_| RollError("Invalid repeat count".into()))?;
        (n, c.get(2).unwrap().as_str().trim())
    } else {
        (1, raw)
    };
    if repeat_count == 0 {
        return Err(RollError("Invalid repeat count".into()));
    }
    let formulas = formula_input
        .split(';')
        .map(|s| {
            let formula = s.trim().to_owned();
            let tokens = parse_formula(&formula)?;
            Ok(ParsedFormula { formula, tokens })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(RollRequest {
        repeat_count,
        formulas,
    })
}
pub fn validate_request(request: &RollRequest, limits: &RollLimits) -> Result<()> {
    if request.repeat_count == 0
        || request.repeat_count > limits.max_repeat_count
        || request.repeat_count > 1000
    {
        return Err(RollError(format!(
            "Repeat count exceeds the limit of {}.",
            limits.max_repeat_count
        )));
    }
    if request.formulas.is_empty()
        || request.formulas.len() > limits.max_formulas_per_request
        || request.formulas.len() > 100
    {
        return Err(RollError(format!(
            "Formula count exceeds the limit of {}.",
            limits.max_formulas_per_request
        )));
    }
    let mut total_dice: u64 = 0;
    for f in &request.formulas {
        let dice = validate_tokens(&f.tokens, limits.max_dice_per_formula)?;
        total_dice = total_dice
            .checked_add(dice)
            .ok_or_else(|| RollError("Dice count overflow".into()))?;
    }
    if total_dice.saturating_mul(u64::from(request.repeat_count)) > 100_000 {
        return Err(RollError("Total request dice exceeds safety limit".into()));
    }
    Ok(())
}
pub(crate) fn validate_tokens(tokens: &[Token], max_dice: u32) -> Result<u64> {
    let mut dice = 0u64;
    let mut worst = 0u64;
    for token in tokens {
        match token {
            Token::Dice {
                count,
                sides,
                success_threshold,
                reroll_at_or_below,
                ..
            } => {
                if *count == 0
                    || *sides == 0
                    || success_threshold == &Some(0)
                    || reroll_at_or_below.is_some_and(|r| r == 0 || r > *sides)
                {
                    return Err(RollError("Invalid dice token".into()));
                }
                dice = dice.saturating_add(u64::from(count.unsigned_abs()));
                worst = worst.saturating_add(
                    2 * u64::from(count.unsigned_abs()) * u64::from((*sides).max(1)),
                );
            }
            Token::Modifier { value, .. } => worst = worst.saturating_add(value.unsigned_abs()),
        }
    }
    if dice > u64::from(max_dice.min(10_000)) {
        return Err(RollError(format!(
            "Dice count exceeds the limit of {}",
            max_dice.min(10_000)
        )));
    }
    if worst > MAX_SAFE as u64 {
        return Err(RollError("Result exceeds safe integer range".into()));
    }
    Ok(dice)
}
pub fn describe_formula(tokens: &[Token]) -> String {
    tokens
        .iter()
        .enumerate()
        .map(|(i, t)| match t.raw().as_bytes().first() {
            Some(b'+') if i == 0 && matches!(t, Token::Dice { .. }) => t.raw()[1..].to_string(),
            Some(b'+') => format!("+ {}", &t.raw()[1..]),
            Some(b'-') => format!("− {}", &t.raw()[1..]),
            _ => t.raw().to_owned(),
        })
        .collect::<Vec<_>>()
        .join("  ")
}
