use rollz_core::{execute_roll, RollError, RollMode};
use serde::Deserialize;
use serde_json::Value;
#[derive(Debug, Deserialize)]
struct Draw {
    count: u32,
    sides: u32,
    numbers: Vec<u32>,
}
#[derive(Deserialize)]
struct Case {
    input: String,
    mode: Value,
    draws: Vec<Draw>,
    expected: Option<Value>,
}
#[test]
fn pwa_reference_tokens_results_and_exact_draw_requests() {
    let mut cases: Vec<Case> = serde_json::from_str(include_str!("reference.json")).unwrap();
    if let Ok(path) = std::env::var("ROLLZ_MATRIX") {
        let matrix: Vec<Case> =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        cases.extend(matrix);
    }
    for case in cases {
        let mode = serde_json::from_value::<RollMode>(case.mode).unwrap();
        let mut batches = case.draws.into_iter();
        let actual =
            futures::executor::block_on(execute_roll(&case.input, mode, |count, sides| {
                let next = batches
                    .next()
                    .unwrap_or_else(|| panic!("{} unexpected draw", case.input));
                assert_eq!(
                    (count, sides),
                    (next.count, next.sides),
                    "{} draw",
                    case.input
                );
                std::future::ready(Ok(next.numbers))
            }));
        if let Some(expected) = case.expected {
            assert_eq!(
                serde_json::to_value(actual.unwrap_or_else(|e| panic!("{}: {}", case.input, e)))
                    .unwrap(),
                expected,
                "{}",
                case.input
            );
        } else {
            assert!(actual.is_err(), "{}", case.input);
        }
        assert!(batches.next().is_none(), "{} unused draws", case.input);
    }
}
#[test]
fn invalid_draws_and_oversized_requests_fail_closed() {
    for values in [vec![], vec![0], vec![7], vec![1, 2]] {
        assert!(
            futures::executor::block_on(execute_roll("1d6", RollMode::default(), |_, _| {
                std::future::ready(Ok(values.clone()))
            }))
            .is_err()
        );
    }
    for input in ["101d6", "21x 1d6", "1d4294967296", "1d6+9007199254740992"] {
        assert!(
            futures::executor::block_on(execute_roll(
                input,
                RollMode::default(),
                |_, _| -> std::future::Ready<rollz_core::Result<Vec<u32>>> {
                    panic!("draw before validation")
                }
            ))
            .is_err(),
            "{input}"
        );
    }
    let err = futures::executor::block_on(execute_roll("1d6", RollMode::default(), |_, _| {
        std::future::ready(Err(RollError("source unavailable".into())))
    }))
    .unwrap_err();
    assert_eq!(err.to_string(), "source unavailable");
}
#[test]
fn native_crypto_and_provider_provenance_are_explicit() {
    use rollz_core::{crypto_draw, execute_roll_with_source, DrawBatch, RandomSource, RollLimits};
    assert_eq!(crypto_draw(8, 1).unwrap(), vec![1; 8]);
    assert!(crypto_draw(1, 0).is_err());
    assert!(crypto_draw(16, u32::MAX).unwrap().iter().all(|n| *n > 0));
    let mut trial = 0;
    let batch = futures::executor::block_on(execute_roll_with_source(
        "1d6R1;1d4",
        RollMode::default(),
        &RollLimits::default(),
        |index, count, _| {
            trial += 1;
            let source = if index == 0 && trial == 2 {
                RandomSource::Crypto
            } else {
                RandomSource::Randomorg
            };
            std::future::ready(Ok(DrawBatch {
                numbers: vec![1; count as usize],
                source,
            }))
        },
    ))
    .unwrap();
    assert_eq!(
        batch.executions[0].result.random_source,
        Some(RandomSource::Crypto)
    );
    assert_eq!(
        batch.executions[1].result.random_source,
        Some(RandomSource::Randomorg)
    );
}

#[test]
fn parser_description_preserves_raw_sign_spelling() {
    use rollz_core::{describe_formula, parse_formula};
    for (input, expected) in [
        ("+1D6+2-3-2d4", "1D6  + 2  − 3  − 2d4"),
        ("+2+1d6", "+ 2  + 1d6"),
        ("-2+d6", "− 2  + d6"),
        ("d6 R1 >=4", "d6R1>=4"),
    ] {
        assert_eq!(describe_formula(&parse_formula(input).unwrap()), expected);
    }
    assert_eq!(describe_formula(&[]), "");
}

#[test]
fn parser_rejects_bad_tokens_without_relying_on_request_validation() {
    use rollz_core::parse_formula;
    for input in [
        "1d0",
        "0d6",
        "1d6>=0",
        "1d6R0",
        "1d6R7",
        "1d6R1R2",
        "1d6>=2>=3",
        "garbage1d6",
        "1d6garbage",
    ] {
        assert!(parse_formula(input).is_err(), "{input}");
    }
}
#[test]
fn inclusive_request_limits_and_absolute_caps() {
    use rollz_core::{parse_roll_request, prepare_roll, validate_request, RollLimits};
    let mode = RollMode::default();
    let limits = RollLimits::default();
    let input = format!("d{}6", " ".repeat(498));
    assert_eq!(input.len(), 500);
    assert!(prepare_roll(&input, mode.clone(), &limits).is_ok());
    assert!(prepare_roll(&format!("d{}6", " ".repeat(499)), mode.clone(), &limits).is_err());
    let request = |s: &str| parse_roll_request(s).unwrap();
    let validate = |s: &str, limits: &RollLimits| validate_request(&request(s), limits);
    assert!(validate("20x1d6", &limits).is_ok());
    assert!(validate("21x1d6", &limits).is_err());
    let formulas = |n: usize| vec!["1d6"; n].join(";");
    assert!(validate(&formulas(10), &limits).is_ok());
    assert!(validate(&formulas(11), &limits).is_err());
    assert!(validate("100d6", &limits).is_ok());
    assert!(validate("101d6", &limits).is_err());
    let expanded = RollLimits {
        max_repeat_count: 2000,
        max_formulas_per_request: 200,
        max_dice_per_formula: 20000,
        max_input_length: 30000,
    };
    assert!(validate("1000x1d6", &expanded).is_ok());
    assert!(validate("1001x1d6", &expanded).is_err());
    assert!(validate(&formulas(100), &expanded).is_ok());
    assert!(validate(&formulas(101), &expanded).is_err());
    assert!(validate("10000d6", &expanded).is_ok());
    assert!(validate("10001d6", &expanded).is_err());
    assert!(validate("100x1000d6", &expanded).is_ok());
    assert!(validate("101x1000d6", &expanded).is_err());
    assert!(prepare_roll(&format!("d{}6", " ".repeat(19998)), mode.clone(), &expanded).is_ok());
    assert!(prepare_roll(&format!("d{}6", " ".repeat(19999)), mode, &expanded).is_err());
    let mut invalid = request("1d6");
    invalid.repeat_count = 0;
    assert!(validate_request(&invalid, &limits).is_err());
    let mut invalid = request("1d6");
    invalid.formulas.clear();
    assert!(validate_request(&invalid, &limits).is_err());
}
#[test]
fn validates_direct_tokens_and_conservative_safe_integer_boundary() {
    use rollz_core::{evaluate_tokens, prepare_roll, RollLimits, Token};
    let mode = RollMode::default();
    let limits = RollLimits::default();
    let eval = |token| {
        futures::executor::block_on(evaluate_tokens(
            &[token],
            mode.clone(),
            |_, _| -> std::future::Ready<rollz_core::Result<Vec<u32>>> {
                panic!("invalid token reached RNG")
            },
        ))
    };
    for (count, sides, threshold, reroll) in [
        (0, 6, None, None),
        (1, 0, None, None),
        (1, 6, Some(0), None),
        (1, 6, None, Some(0)),
        (1, 6, None, Some(7)),
    ] {
        assert!(eval(Token::Dice {
            count,
            sides,
            raw: "test".into(),
            success_threshold: threshold,
            reroll_at_or_below: reroll
        })
        .is_err());
    }
    let max = 9_007_199_254_740_991i64;
    let worst = 2 * 4 * 6;
    let input = format!("4d6+{}", max - worst);
    assert!(prepare_roll(&input, mode.clone(), &limits).is_ok());
    assert!(prepare_roll(&format!("4d6+{}", max - worst + 1), mode.clone(), &limits).is_err());
    assert!(prepare_roll(&format!("4d6-{}", max - worst + 1), mode, &limits).is_err());
}
