use crate::*;
use std::{collections::BTreeMap, future::Future};
fn sum(values: &[u32]) -> i64 {
    values.iter().map(|v| i64::from(*v)).sum()
}
fn signed(value: i64, count: i32) -> i64 {
    if count < 0 {
        -value
    } else {
        value
    }
}
fn matches_count(mask: &[bool]) -> u32 {
    mask.iter().filter(|x| **x).count() as u32
}
async fn draw_checked<F, Fut>(draw: &mut F, count: u32, sides: u32) -> Result<Vec<u32>>
where
    F: FnMut(u32, u32) -> Fut,
    Fut: Future<Output = Result<Vec<u32>>>,
{
    let vals = draw(count, sides).await?;
    if vals.len() != count as usize || vals.iter().any(|n| *n == 0 || *n > sides) {
        return Err(RollError("Random provider returned invalid dice".into()));
    }
    Ok(vals)
}
pub async fn evaluate_tokens<F, Fut>(
    tokens: &[Token],
    mode: RollMode,
    mut draw: F,
) -> Result<RollResult>
where
    F: FnMut(u32, u32) -> Fut,
    Fut: Future<Output = Result<Vec<u32>>>,
{
    crate::parser::validate_tokens(tokens, 10_000)?;
    let mode = mode.normalized();
    let mut result = RollResult {
        random_source: None,
        total: 0,
        tokens: tokens.to_vec(),
        token_results: tokens
            .iter()
            .map(|t| matches!(t, Token::Dice { .. }).then(TokenResult::default))
            .collect(),
        advantage_mode: mode.advantage_mode,
        success_mode: mode.success_mode,
        total_kind: TotalKind::Total,
        critical_failure: None,
        success_bonus_count: None,
    };
    let first_dice = tokens.iter().position(|t| matches!(t, Token::Dice { .. }));
    if mode.success_mode {
        result.total_kind = TotalKind::Successes;
        let Some(i) = first_dice else {
            return Ok(result);
        };
        let Token::Dice { count, sides, .. } = tokens[i] else {
            unreachable!()
        };
        let vals = draw_checked(&mut draw, count.unsigned_abs(), sides).await?;
        let mask: Vec<bool> = vals.iter().map(|v| v % 2 == 0).collect();
        let successes = matches_count(&mask);
        let crit = successes == 0;
        let bonus = if successes == count.unsigned_abs() {
            draw_checked(&mut draw, count.unsigned_abs(), sides).await?
        } else {
            vec![]
        };
        let bonus_count = bonus.iter().filter(|v| *v % 2 == 0).count() as u32;
        let subtotal = if crit {
            0
        } else {
            i64::from(successes + bonus_count)
        };
        result
            .token_results
            .iter_mut()
            .enumerate()
            .for_each(|(idx, t)| {
                if idx != i {
                    if let Some(t) = t {
                        t.ignored = true;
                    }
                }
            });
        result.token_results[i] = Some(TokenResult {
            final_rolls: vals,
            success_matches: mask,
            success_count: successes,
            bonus_rolls: bonus,
            subtotal,
            ..Default::default()
        });
        let mods: i64 = tokens
            .iter()
            .filter_map(|t| {
                if let Token::Modifier { value, .. } = t {
                    Some(*value)
                } else {
                    None
                }
            })
            .sum();
        result.total = if crit { 0 } else { subtotal + mods };
        result.critical_failure = Some(crit);
        result.success_bonus_count = Some(bonus_count);
        return Ok(result);
    }
    if tokens.iter().any(Token::advanced) {
        result.advantage_mode = AdvantageMode::None;
        if first_dice.is_some()
            && tokens.iter().all(|t| {
                !matches!(
                    t,
                    Token::Dice {
                        success_threshold: None,
                        ..
                    }
                )
            })
        {
            result.total_kind = TotalKind::Successes;
        }
        for (i, t) in tokens.iter().enumerate() {
            match t {
                Token::Modifier { value, .. } => result.total += value,
                Token::Dice {
                    count,
                    sides,
                    success_threshold,
                    reroll_at_or_below,
                    ..
                } => {
                    let originals = draw_checked(&mut draw, count.unsigned_abs(), *sides).await?;
                    let mut finals = originals.clone();
                    let reroll_mask: Vec<bool> = originals
                        .iter()
                        .map(|v| reroll_at_or_below.is_some_and(|r| *v <= r))
                        .collect();
                    let reroll_count = matches_count(&reroll_mask);
                    if reroll_count > 0 {
                        let mut rerolls = draw_checked(&mut draw, reroll_count, *sides)
                            .await?
                            .into_iter();
                        for (n, mask) in finals.iter_mut().zip(&reroll_mask) {
                            if *mask {
                                *n = rerolls.next().unwrap();
                            }
                        }
                    }
                    let success_matches: Vec<bool> = success_threshold
                        .map(|s| finals.iter().map(|v| *v >= s).collect())
                        .unwrap_or_default();
                    let success_count = matches_count(&success_matches);
                    let subtotal = signed(
                        if success_threshold.is_some() {
                            i64::from(success_count)
                        } else {
                            sum(&finals)
                        },
                        *count,
                    );
                    result.total += subtotal;
                    result.token_results[i] = Some(TokenResult {
                        final_rolls: finals,
                        original_rolls: if reroll_at_or_below.is_some() {
                            originals
                        } else {
                            vec![]
                        },
                        reroll_mask,
                        success_matches,
                        success_count,
                        subtotal,
                        ..Default::default()
                    });
                }
            }
        }
        return Ok(result);
    }
    let mut needs = BTreeMap::<u32, u32>::new();
    let advantage = mode.advantage_mode != AdvantageMode::None;
    for (i, t) in tokens.iter().enumerate() {
        if let Token::Dice { count, sides, .. } = t {
            *needs.entry(*sides).or_default() +=
                count.unsigned_abs() + u32::from(advantage && Some(i) == first_dice);
        }
    }
    let mut pools = BTreeMap::new();
    for (sides, count) in needs {
        pools.insert(
            sides,
            draw_checked(&mut draw, count, sides).await?.into_iter(),
        );
    }
    for (i, t) in tokens.iter().enumerate() {
        match t {
            Token::Modifier { value, .. } => result.total += value,
            Token::Dice { count, sides, .. } => {
                let pool = pools.get_mut(sides).unwrap();
                let mut detail = TokenResult::default();
                if advantage && Some(i) == first_dice {
                    let a = pool.next().unwrap();
                    let b = pool.next().unwrap();
                    let (kept, discarded) = if mode.advantage_mode == AdvantageMode::Advantage {
                        (a.max(b), a.min(b))
                    } else {
                        (a.min(b), a.max(b))
                    };
                    let rest: Vec<u32> = pool.take((count.unsigned_abs() - 1) as usize).collect();
                    detail.final_rolls =
                        std::iter::once(kept).chain(rest.iter().copied()).collect();
                    detail.advantage_pair = Some([a, b]);
                    detail.kept_first = Some(kept);
                    detail.discarded_first = Some(discarded);
                    detail.rest_drawn = Some(rest);
                } else {
                    detail.final_rolls = pool.take(count.unsigned_abs() as usize).collect();
                }
                detail.subtotal = signed(sum(&detail.final_rolls), *count);
                result.total += detail.subtotal;
                result.token_results[i] = Some(detail);
            }
        }
    }
    Ok(result)
}
pub async fn execute_roll<F, Fut>(input: &str, mode: RollMode, draw: F) -> Result<RollBatch>
where
    F: FnMut(u32, u32) -> Fut,
    Fut: Future<Output = Result<Vec<u32>>>,
{
    execute_roll_with_limits(input, mode, &RollLimits::default(), draw).await
}
pub fn prepare_roll(
    input: &str,
    mode: RollMode,
    limits: &RollLimits,
) -> Result<(RollRequest, RollMode)> {
    if input.trim().encode_utf16().count() > limits.max_input_length.min(20_000) {
        return Err(RollError(format!(
            "Formula length exceeds the limit of {} characters.",
            limits.max_input_length
        )));
    }
    let request = parse_roll_request(input)?;
    validate_request(&request, limits)?;
    let mode = mode.normalized();
    if request.formulas[0].tokens.iter().any(Token::advanced)
        && (mode.success_mode || mode.advantage_mode != AdvantageMode::None)
    {
        return Err(RollError(
            "Inline advanced dice conflict with global roll mode".into(),
        ));
    }
    Ok((request, mode))
}
pub async fn execute_roll_with_limits<F, Fut>(
    input: &str,
    mode: RollMode,
    limits: &RollLimits,
    mut draw: F,
) -> Result<RollBatch>
where
    F: FnMut(u32, u32) -> Fut,
    Fut: Future<Output = Result<Vec<u32>>>,
{
    execute_roll_indexed(input, mode, limits, |_, count, sides| draw(count, sides)).await
}
/// Draw callback receives the zero-based execution index for source provenance.
pub async fn execute_roll_indexed<F, Fut>(
    input: &str,
    mode: RollMode,
    limits: &RollLimits,
    mut draw: F,
) -> Result<RollBatch>
where
    F: FnMut(usize, u32, u32) -> Fut,
    Fut: Future<Output = Result<Vec<u32>>>,
{
    let (request, mode) = prepare_roll(input, mode, limits)?;
    let mut executions = Vec::new();
    for _ in 0..request.repeat_count {
        for (idx, f) in request.formulas.iter().enumerate() {
            let execution = executions.len();
            let result = evaluate_tokens(
                &f.tokens,
                if idx == 0 {
                    mode.clone()
                } else {
                    RollMode::default()
                },
                |count, sides| draw(execution, count, sides),
            )
            .await?;
            executions.push(RollExecution {
                formula: f.formula.clone(),
                result,
            });
        }
    }
    Ok(RollBatch {
        input: input.to_string(),
        request,
        mode,
        executions,
    })
}

/// Execute with a caller-provided, fallible async source and label each formula.
/// The provider is responsible for networking, timeout and quota policy.
pub async fn execute_roll_with_source<F, Fut>(
    input: &str,
    mode: RollMode,
    limits: &RollLimits,
    mut draw: F,
) -> Result<RollBatch>
where
    F: FnMut(usize, u32, u32) -> Fut,
    Fut: Future<Output = Result<DrawBatch>>,
{
    use std::sync::{Arc, Mutex};
    let sources = Arc::new(Mutex::new(BTreeMap::new()));
    let mut batch = execute_roll_indexed(input, mode, limits, |index, count, sides| {
        let pending = draw(index, count, sides);
        let sources = Arc::clone(&sources);
        async move {
            let batch = pending.await?;
            let mut labels = sources
                .lock()
                .map_err(|_| RollError("Source state unavailable".into()))?;
            let source = labels.entry(index).or_insert(batch.source);
            if batch.source == RandomSource::Crypto {
                *source = RandomSource::Crypto;
            }
            Ok(batch.numbers)
        }
    })
    .await?;
    let labels = sources
        .lock()
        .map_err(|_| RollError("Source state unavailable".into()))?;
    for (index, execution) in batch.executions.iter_mut().enumerate() {
        execution.result.random_source = labels.get(&index).copied();
    }
    Ok(batch)
}
