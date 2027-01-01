# Mutation testing

The aim is to detect changes that turn a valid roll into an invalid one, weaken validation or misreport the random source. Tests exercise full roll results and actual draw requests; mutation coverage is not a statistical certification of randomness.

## Campaign scope and results (2027-01-01)

Baseline: `main` merge `658839320f2267f12aa588a97067452b955dd803` (PWA oracle `aa3071a3`). All available mutation candidates for first-party native Rust (including `random-org`), WASM-only Rust and JavaScript were enumerated. Tool versions: cargo-mutants 27.1.0, StrykerJS 10.3.0. No production function excluded to improve the score. The WASM-only source is excluded **only from the native campaign** and compiled/exercised with every generated WASM mutant in its separate campaign. There were no Stryker-generated mutations in the minimal browser entrypoint, so four deliberate loader faults supplement it.

| Campaign | Initial generated | Initial detected | Initial score | Final generated | Killed by test | Timeout | Unviable | Survived | Raw detection score |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Native Rust | 254 | 178 | 73.86% | 266 | 249 | 3 | 13 | 1 | 99.60% |
| WASM ABI (Rust, executed in Node WASM) | 20 | 9 | 50.00% | 20 | 18 | 0 | 2 | 0 | 100.00% |
| JavaScript adapter + Node entry | 304 | 119 | 39.14% | 309 | 305 | 4 | 0 | 0 | 100.00% |
| Chromium loader seeded mutations | not run | – | – | 4 | 4 | 0 | 0 | 0 | 100.00% |
| **Total** | **578** | **306** | **54.35%** | **599** | **576** | **7** | **15** | **1** | **99.83%** |

Raw score = (killed + timeouts) / (generated − unviable). Assertion-only kill score on viable mutants is **98.63% (576/584)**. Seven timeout outcomes are explicit, not relabelled as assertion kills. Three native arithmetic/comparison mutations caused the rejection sampler to fail/hang during a real crypto fallback test; the diagnostic logs also showed the bounded deterministic tests failed. The four JS timeout mutants delete/alter loop progression or invert rejection. The native `src/engine.rs:7:14` mutation `<`→`<=` in `signed` is equivalent for all reachable valid dice counts: zero is rejected before that helper is called. It is still generated, counted and documented in `tests/mutation-equivalents.json`. No unexplained survivors remain. The increased candidate counts are due to added validation and extracted testable seams, not selective exclusion.

The native second full campaign was rechecked on all 32 `src/lib.rs` candidates after bounding the deterministic entropy fixture (same outcomes). The WASM test harness compiles mutated `src/wasm.rs` and drives the real WebAssembly module, avoiding false native survivors caused by `cfg(target_arch = "wasm32")`. Stryker runs the adapter through the Node WASM entrypoint; Chromium runs the same unmutated API contracts and executes seeded browser-entry faults. Results do not claim that every imaginable defect or statistical weakness was considered.

## Changes prompted by survivors

- Assert parse and describe contracts independently from end-to-end execution. Verify inclusive configurable and absolute repeat/formula/dice bounds, aggregate budget and safe integer arithmetic, and invalid externally supplied tokens before RNG calls.
- Deterministically supply entropy words at the exact rejection-sampling boundary, including the 32-bit upper edge. Keep OS entropy in the real public API; inject controlled words only through the private seam.
- Exercise quota estimates, cooldown expiration, equality boundaries, serialized requests, zero quota behavior, and both content-length and streamed response limits using real loopback HTTP. No production RANDOM.ORG contact is made.
- Exercise all public JS helpers and the raw WASM ABI, including malformed and non-integral provider results, error messages, source labels within/across formulas, and runtime types. A non-string input could crash Chromium when forwarded to the WASM string binding: validate the type in JavaScript before crossing the ABI. Confirmed failing on Chromium before the fix and passing after it.
- Enforce RANDOM.ORG integer API limits in the JS adapter before making a request (10,000 integers, max 1,000,000,000); cryptographic fallback retains its wider valid dimensions. Mock malformed, out-of-range and HTTP failure responses and verify request parameters. The PWA's normal roll semantics remain unchanged.
- Seed four browser loader faults: missing WASM initialization, invalid WASM URL, wrong binding object, missing adapter exports. All fail actual Chromium checks.

## Reproduce locally

From the repository root, install Rust with `wasm32-unknown-unknown`, wasm-bindgen-cli 0.2.132, cargo-mutants 27.1.0, Node 24, Python Playwright 1.62.0 with Chromium. Use an actual pinned reference checkout and the 617 cases before mutation, not live randomness:

```sh
git clone https://github.com/Virlez/rollz.git /tmp/rollz-reference
git -C /tmp/rollz-reference checkout aa3071a3a71f85a922eb43984670eabe24a3d211
node tests/generate-matrix.mjs /tmp/rollz-reference
export ROLLZ_MATRIX="$PWD/tests/generated-matrix.json"
cargo test --locked --all-features
npm ci --ignore-scripts
npm run build
npm test
python tests/chromium.py
```

Native full campaign: `cargo mutants --jobs 3 --timeout 15 --build-timeout 240 --cargo-arg=--locked`. The configuration in `.cargo/mutants.toml` enables all features and excludes only WASM-only Rust from native execution. Inspect `mutants.out` then run the gate against the generated list count. A nonzero mutation exit is expected when survivors/timeouts exist; never suppress baseline or tool failures.

```sh
python scripts/mutate-wasm.py
npm run test:mutation:js
npm run test:mutation:browser
python scripts/mutate-entrypoints.py
python -m unittest discover -s tests -p test_mutation_gate.py
```

CI runs a four-shard full native campaign on ready PRs or manual dispatch, not duplicate push+PR workflows for the same branch. It also executes all generated WASM and JS mutants plus the browser seeds, and archives raw reports, per-candidate output and JSON summaries. The gate checks candidate completeness, unexpected errors, score thresholds (95% native/JS, 100% viable WASM and seeded loader), and fails on every unexplained survivor. Equivalent mutants are allowlisted with a reason only for gate disposition, not suppressed or removed from the denominator. The gate itself has independent tests for incomplete/duplicate output, timeouts, unknown errors and equivalent handling.
