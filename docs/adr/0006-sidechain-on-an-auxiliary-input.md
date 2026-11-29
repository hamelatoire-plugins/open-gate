---
status: accepted (built)
---

# The sidechain is an auxiliary input with an External switch

Both layouts (stereo and mono) declare one auxiliary input named "Sidechain" with as many channels as the main bus, which hosts show as the plugin's sidechain in VST3 and CLAP. The **External** switch chooses the key: off, the gate listens to its own input; on, to the sidechain. A switch is needed because a plugin can't tell an unconnected sidechain from a silent one: hosts pass silence for both. With External on and nothing routed, the gate stays closed, as stock gates do.

The key then goes through a 12 dB/octave high-pass (off at 20 Hz) and low-pass (off at 20 kHz), so a kick gate can ignore hi-hat spill or a vocal gate can ignore rumble. **Listen** plays the filtered key instead of the gated audio, to set those filters by ear.

## Considered Options

- **Switching to the sidechain automatically when it has signal:** surprising when a send is routed but quiet, and impossible to tell apart from no routing.

## Consequences

- Hosts differ in how they route to a sidechain. The README says where to look in the common ones.
