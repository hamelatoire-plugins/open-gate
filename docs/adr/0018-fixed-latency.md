---
status: accepted
---

# The latency is fixed at the longest lookahead

Replaces the latency part of ADR 0005. After Open Bass Pedalboard's ADR 0078.

## Context

ADR 0005 reported the lookahead as latency, and `process` called `set_latency_samples` whenever the knob moved. CLAP 1.2 allows the latency to change only inside `activate()`, and nice-plug notifies the host at once when the plugin is deactivated, which clap-validator fails.

## Decision

- The latency is `MAX_LOOKAHEAD_MS` (10 ms), reported from `activate()` only.
- The audio is always delayed by that much. The key is delayed by it minus the lookahead, so the gate still hears the audio `lookahead` ahead.

## Considered

- Reading Lookahead only in `activate()`: no latency at the default, but the knob would do nothing until the host restarted the plugin.

## Consequences

- The plugin is 10 ms late even with Lookahead at 0. Hosts that compensate hide this on playback; live monitoring through the plugin hears it.
- Saved sessions sound the same. Lookahead can now be automated without clicks in the audio or latency changes.
