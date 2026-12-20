---
status: accepted (built)
---

# Lookahead delays the audio and is reported as latency

Lookahead (0 to 10 ms) delays the audio but not the key, so the gate starts opening before a transient reaches the output and the start of a drum hit isn't shaved off. The delay lines are sized for 10 ms when the sample rate is set, so changing Lookahead never allocates. The plugin reports the delay to the host as latency, at activation and whenever Lookahead changes, so the host keeps the track in time with the others. Listen goes through the same delay, so the latency doesn't jump when you switch it.

## Considered Options

- **A fixed lookahead:** steady latency, but every instance would be late even when nothing needs it. The default is 0.

## Consequences

- Changing Lookahead changes the latency. Hosts handle that, but some briefly glitch when it changes during playback, so it isn't something to automate.
- The standalone can't report latency, so its output is late by the lookahead.

The latency is now fixed at the longest lookahead: see ADR 0018.
