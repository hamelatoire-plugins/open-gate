---
status: accepted (built)
---

# The gain computer: hysteresis, a hold before release, and ramps through the range

`src/dsp.rs` turns the key's level into a target gain each sample:

- **Gate mode** opens when the level reaches the Threshold and closes only when it falls below the close threshold, which is Threshold minus **Hysteresis**. Hysteresis is stored relative to the threshold rather than as a second absolute level, so the close threshold can never end up above the open one, and moving the threshold moves both. The waveform draws both lines.
- **Expander mode** applies `(level − threshold) × (ratio − 1)` dB below the threshold and nothing above it, never going lower than the Range. Hysteresis doesn't apply.
- **Range** is how far a closed gate turns the signal down, from 0 to −100 dB. −100 dB (shown as −inf) is true silence rather than a tiny gain.

The gain then moves to the target linearly in dB: up through the whole range in the Attack time, down through it in the Release time. Whenever the target is below the gain, the gain first waits for the **Hold** time. Any moment the target is at or above the gain again restarts the hold. Flip is applied after all this ([ADR 0007](0007-flip-and-stereo-link.md)), so Attack still means "how fast it reacts when the key gets loud".

## Considered Options

- **An absolute close threshold:** what some gates show. It allows a close threshold above the open one, which has no meaning, and needs both knobs moved together. The relative knob does the same job, and the display still shows the absolute level of each line.
- **One-pole (exponential) attack and release:** the usual compressor ballistics, but the time constant says little about when the gate is actually shut, and the tests couldn't check exact timings. A linear ramp in dB sounds like an exponential fade and takes exactly the time on the knob.

## Consequences

- Attack and Release are times through the whole Range, so with a small range the gain moves fewer dB per second than with a large one, but still takes the time on the knob.
- The tests check the hysteresis states, that Hold delays the release by exactly the hold time, the range floor, and the expander against its formula.
