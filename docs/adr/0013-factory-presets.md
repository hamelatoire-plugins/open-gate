---
status: accepted (built)
---

# Factory presets

A PRESET menu in the header, next to SIMPLE and ADVANCED so it shows in both views, offers starting points: Tight Kick, Snare with Room, Tom Bleed Cleanup, Vocal Noise Floor, Gentle Expander, Guitar Amp Hiss, Gated Reverb Chop and Duck Under Kick. They live in `src/presets.rs` as lists of parameter values by ID, in plain units (switches 0 or 1, Mode by its index).

- **A preset sets every parameter except the kept ones.** Any parameter a preset doesn't list goes back to its default, so a preset always lands on the same sound whatever was set before. The kept ones (`KEPT`) are the External sidechain switch, which depends on what the session routes to the plugin, and Listen, which is for monitoring. Mode and Flip are not kept: a gate, an expander and a ducker are different sounds. Gated Reverb Chop and Duck Under Kick work best keyed from another track, so their descriptions say to switch on External.
- **Presets go through the host.** Applying one sets each parameter with a begin/set/end gesture through the `GuiContext`, like a knob move, so the host can undo it and records it as automation.
- **The menu shows "Custom" once a knob moves.** It shows the name of the preset every parameter still matches, or "Custom" when none does. Moving a kept control doesn't count. Hovering a preset shows what it's for.

The menu made the header too wide for the advanced view's switches, so Flip, External and Listen move to a row of their own under it when the window hasn't room for them on the same line.

## Considered Options

- **Host presets only (CLAP/VST3 preset files):** each host shows them differently and some not at all; the menu is the same everywhere. Hosts can still save their own presets as usual.
- **Leave unlisted parameters alone:** a preset would sound different depending on what was set before, and the menu couldn't tell whether it still applies.
- **Set the parameters directly instead of through the host:** the host wouldn't know they changed, so undo, automation and the host's display would be out of step.
- **Have presets switch on External:** with nothing routed to the sidechain the gate would hear silence and stay shut.

## Consequences

- A new parameter goes back to its default whenever a preset is applied. Give it a value in the presets that need one, or add it to `KEPT`.
- `nan_free_through_every_preset`, `presets_name_real_parameters_in_range` and `an_applied_preset_is_recognised_until_a_knob_moves` cover the presets; how they sound still needs listening to.
- The menu isn't saved: it's worked out from the parameters, so a session reopens on the preset it still matches. User presets are saved, though, as files ([ADR 0015](0015-user-presets.md)); the menu's selection of one is saved with the session.
