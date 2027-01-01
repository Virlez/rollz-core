# Rollz Core

Single Rust dice engine with a WebAssembly adapter for Rollz's PWA and Discord bot, and a native API for Nexus RP. Retains the original [Rollz](https://github.com/Virlez/rollz) GPL-3.0-only license. This is a standalone port; consumers are **not migrated or deployed by this repository**.

## Compatibility contract

The PWA at commit [`aa3071a3`](https://github.com/Virlez/rollz/tree/aa3071a3a71f85a922eb43984670eabe24a3d211) is the reference. The 41 frozen cases in `tests/reference.json` include invalid grammar, negative dice/modifiers, multiple dice sizes, reroll-once (`R2`), thresholds (`>=4`), mixed totals, all-odd failure and all-even bonus, and repeats (`2x d20+6;d10`). Both `advantage` and `successMode` apply **only to the first formula of each repetition**, matching the PWA rather than the former Discord `executeRoll` behavior. A global mode with advanced suffixes in that first formula is rejected (later formulas may have inline suffixes). Only the first die in the first dice group gets advantage/disadvantage. Complete results include kept/discarded dice, originals/reroll mask, successes/bonus, subtotal and, when supplied, source metadata.

Default batch limits from the bot: 20 repeats, 10 formulas, 100 dice per formula, 500 UTF-16 input code units. Validation precedes RNG calls. Additional absolute limits (1,000 repeats, 100 formulas, 10,000 dice per formula, 100,000 base dice across a request, 20,000 UTF-16 input units, u32 dice sides/positive thresholds and JS-safe integer totals) protect against overflow and unbounded work. Custom limits cannot bypass these ceilings. Malformed results (wrong count, non-integral or out-of-range dice) fail rather than silently inventing rolls. The PWA's former unbounded pathological inputs are intentionally not supported.

## Rust

Add to a consumer's `Cargo.toml` from a reviewed commit or tag:

```toml
rollz-core = { git = "https://github.com/Virlez/rollz-core.git", rev = "<reviewed commit>", features = ["random-org"] }
```

```rust
use rollz_core::{execute_crypto, RollLimits, RollMode};
// Inside a native async function:
let batch = execute_crypto("2d6R1>=4+2", RollMode::default(), &RollLimits::default()).await?;
println!("{}", batch.executions[0].result.total);
```

`execute_crypto` uses OS-backed cryptographic randomness and labels the result `randomSource: "crypto"` (not certified physical true randomness). `execute_roll_with_source` takes an async `(execution_index, count, sides) -> Result<DrawBatch>` for custom native providers. A formula with any fallback draw is marked `crypto`; deterministic `execute_roll` has no source claim. `evaluate_tokens`, `parse_formula`, `parse_roll_request`, `prepare_roll`, and `describe_formula` are available independently. No HTTP client or UI dependency is required by the default offline Rust engine.

### Native RANDOM.ORG (optional feature)

Enable `random-org` to use the native HTTPS provider directly, with Tokio as the async runtime. Create one client per application and reuse it across rolls.

```rust
use rollz_core::{RandomOrgClient, RandomPolicy, RollLimits, RollMode};
// Set this to an operator-approved, public support contact for the application.
let contact = std::env::var("ROLLZ_RANDOM_ORG_CONTACT")?;
let source = RandomOrgClient::new(&contact)?;
let result = source.roll("2d6+3", RollMode::default(), &RollLimits::default(),
    RandomPolicy::TrueRandomOnly).await?;
println!("{:?}", result.executions[0].result.random_source);
```

- `PreferRandomOrg` (the default policy when explicitly using `RandomPolicy::default()`): try RANDOM.ORG, then OS crypto if unavailable; mark any fallback as `crypto`.
- `TrueRandomOnly`: propagate a provider failure, never return a cryptographic substitute. A successful formula is labelled `randomorg`.
- The client uses the [RANDOM.ORG HTTP integer and quota interfaces](https://www.random.org/clients/http/api/), validates every returned number and checks quota before drawing, caches the estimate for up to 15 minutes, serializes requests, and backs off for 10 minutes after failure/negative quota. Each HTTP request permits up to two minutes, as requested by the [automated client guidelines](https://www.random.org/clients/). The configured operator contact is sent in the User-Agent field; never use an unapproved personal email. The free quota is shared by originating IP, not per character or Discord community. For large-scale hosting, budget/monitor it centrally; no paid API key or service is required by this port.

The PWA/Node adapter retains its existing eight-second fallback behavior for compatibility; the native provider's backoff and quota protections are deliberately stricter for shared servers. Native transport tests use a local HTTP server, never the public generator.

## Browser and Node

Build with a Rust toolchain supporting `wasm32-unknown-unknown` and `wasm-bindgen-cli` **0.2.132** (matching `Cargo.lock`):

```sh
rustup target add wasm32-unknown-unknown
cargo install --locked wasm-bindgen-cli --version 0.2.132
npm run build
npm test
```

The local package retains the `@rollz/core` name and bot-facing exports/types. Browser: import `js/browser.mjs` as an ES module served alongside `pkg/`. Node: import `js/node.mjs` or the conditional package export. Both initialize the same generated WebAssembly module and provide `executeRoll`, `evaluateTokens`, parsing, describing, validation and roll mode helpers. `executeRoll` attempts RANDOM.ORG with an eight-second timeout per draw and validates the response, using Web Crypto rejection sampling when unavailable; source provenance resets for each formula. Node 22+ is required for global Web Crypto and fetch. No npm publication is performed; `npm pack` after building can produce a local integration artifact. Do not copy the `.wasm` alone without its generated JS glue. CI uploads the validated package tarball as `rollz-core-wasm` (no registry publication). The archive includes the Rust source, lockfile and build script along with the GPL license and compiled module.

```js
import { executeRoll } from './js/browser.mjs';
const result = await executeRoll('2x 1d20+6;1d10', { advantageMode: 'advantage' });
console.log(result.executions);
```

`executeRollWithSource` supplies injectable async draw factories for tests or other policies. The provider returns `{numbers, source?}`, source `randomorg` or `crypto`. No real RANDOM.ORG calls are made in automated tests.

## Verification

```sh
cargo fmt --all -- --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --features random-org
cargo clippy --locked --all-targets --features random-org -- -D warnings
cargo clippy --locked --target wasm32-unknown-unknown -- -D warnings
npm run build && npm test
python -m pip install playwright==1.62.0
python -m playwright install chromium
python tests/chromium.py
sh scripts/check-discord-compat.sh
```

The 41 frozen cases can be supplemented by 576 deterministic differential cases, generated from the same pinned PWA revision (24 formulas × 4 modes × 6 request patterns). CI runs the combined 617 cases against native Rust, Node WebAssembly and Chromium. To reproduce: `node tests/generate-matrix.mjs /path/to/rollz`, then set `ROLLZ_MATRIX=tests/generated-matrix.json` for the test commands.

The Chromium suite loads the real browser WASM adapter, comparing full results and deterministic draw requests with the pinned PWA, then testing fallback with platform crypto. The bot check compiles the unchanged Discord bot with this package and tests its actual embed formatter, no Discord credentials or network messages. The fixture snapshot can be regenerated with `node tests/generate-reference.mjs /path/to/rollz` at the pinned revision. Native and WASM fixture tests intentionally use the same reference snapshot; any future contract change needs review against the PWA and independent expectations, not simply updating snapshots.

## Scope and next integration steps

- Core only: the PWA's UI, favorites, client history, localization, and Discord publishing stay owned by the consumers.
- Native RANDOM.ORG transport is available via an optional feature; JS implements the existing online/fallback policy. Consumers still choose the provider policy.
- The original PWA, Discord deployment, and Nexus application are untouched. Integrate with each in its own reviewed PR and run its UI/API regressions before release.

## Mutation testing

[Mutation testing: scope, results, surviving mutants and reproduction](docs/MUTATION-TESTING.md). The ready-PR mutation workflow runs exhaustive candidate campaigns with cargo-mutants and StrykerJS, real WASM execution, and explicit Chromium loader fault injection. Full reports are uploaded as artifacts without skipping unexplained survivors.
