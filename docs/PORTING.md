# Porting contract
The Rollz PWA at `aa3071a3a71f85a922eb43984670eabe24a3d211` is authoritative on grammar and roll behavior. Preserve GPL-3.0-only. Compare full token results and requested batches, not only totals. Global advantage/disadvantage and even/odd success mode apply only to the first formula of each repetition; inline suffixes may occur in later formulas. A first-formula advanced suffix conflicts with a global mode in the PWA UI. The Discord adapter keeps the current exported types and names but deliberately uses the same PWA semantics. Keep actual source provenance per formula; reject invalid provider results and enforce finite limits before rolling. No deployment, no replacement of the original Rollz repos in this initial port.

1. Capture deterministic fixtures from the PWA, then implement the Rust parser and evaluator against them.
2. Add async WASM exports and a JS adapter with injectable draw provider, RANDOM.ORG and Web Crypto fallback. Native Rust accepts an async draw provider, OS-backed crypto or the optional direct RANDOM.ORG client (strict true-random policy or explicitly labelled fallback).
3. Run Rust, Node and Chromium parity with the same fixture set; compile the existing Discord bot against the adapter without changing its repository.
4. Open a PR, no automatic merge, documenting any limits and unfinished integration.
