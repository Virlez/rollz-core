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
