---
status: accepted (built)
---

# The key level is the highest peak of the last 10 ms

The gate compares the key's level with the thresholds every sample. The level is the highest absolute sample of the last 10 ms, kept as four 2.5 ms blocks plus the block being filled, so updating it costs a handful of comparisons and no allocation.

A peak over a window reads a steady tone at its true peak with no ripple down to 100 Hz, so the thresholds mean dBFS peak exactly and line up with the waveform on the display. The level drops as soon as the window has passed, so a gate with no hold closes about 10 ms after the sound stops.

## Considered Options

- **A peak follower with an exponential release:** the classic analog-style detector. With a release short enough to close quickly it ripples on low notes and makes the gate chatter. With one long enough to be smooth, it takes tens of milliseconds to fall 40 dB.
- **RMS:** smoother, but it reads a few dB under the peak, so the threshold wouldn't line up with the waveform the display draws.

## Consequences

- Notes below about 100 Hz can still dip between peaks. Hysteresis and Hold are there for that, and the sidechain high-pass can keep them out of the key altogether.
- The window adds up to 10 ms after the sound stops before the hold starts. The hold-timing test allows for it.
