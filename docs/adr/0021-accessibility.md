---
status: accepted
---

# Keyboard, screen readers and colour

Ported from Open Bass Pedalboard (its ADR 0068).

## Decision

- Every knob takes focus with Tab or a click and shows a ring. Arrows step it (Page Up and Down ten times as far, Shift a tenth), Delete resets it.
- Knobs and the open/closed status give screen readers a role, name and value. Buttons are egui buttons, which already do.
- Text colours reach 4.5:1 and waveform marks 3:1 on their backgrounds; the closed red and the input grey were lightened. Colour pairs stay apart in simulated protanopia, deuteranopia and tritanopia. Tests in `editor.rs` check all of this against the real palette.

## Limits

Dimmed, unused controls are below 4.5:1 on purpose. The waveform itself has no text alternative. Screen readers have not been tried in a host.
