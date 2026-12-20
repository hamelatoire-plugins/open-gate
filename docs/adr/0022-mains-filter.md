---
status: accepted
---

# A mains-hum filter on the detector

From the gate research in Open Bass Pedalboard (its ADR 0039).

## Context

Hum above the close threshold holds a gate open, whatever the hysteresis.

## Decision

A "Hum" switch in the advanced view: Off (default), 50 Hz or 60 Hz. It notches that frequency and its second harmonic (Q 8) out of the key, before the sidechain filters. The audio is untouched. The parameter is `sc_mains`, and presets leave it alone, since it depends on where the user is.

## The rest of that research

- Hold and Range: already here.
- A 25 ms detector window in place of 10 ms: not taken. It was for notes near 41 Hz, and it would change how saved sessions sound (ADR 0004).
- A 30 Hz high-pass with the notches: not taken. The sidechain high-pass is already a control.
