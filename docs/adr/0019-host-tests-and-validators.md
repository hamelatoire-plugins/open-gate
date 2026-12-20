---
status: accepted
---

# Test block-size independence, and run validators in CI

Ported from Open Bass Pedalboard (its ADR 0069).

## Decision

- `src/host_tests.rs` checks that the output is identical at host blocks of 1 to 4096 samples, mono and stereo, and that common sample rates give finite output and a fixed latency. The gate runs sample by sample, so no fix was needed. These tests keep it so.
- A `validate` job runs `clap-validator` 0.4.1 on the CLAP (Windows, Linux) and `pluginval` 1.0.4 on the VST3 (Windows). It has `continue-on-error` and is not one of the ruleset's required checks.
