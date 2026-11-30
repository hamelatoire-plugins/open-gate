---
status: accepted (built)
---

# Simple and advanced views

The window has two views, picked with SIMPLE and ADVANCED at the top:

- **Simple** (the default) shows the Gate and Expander buttons and one row of knobs: Threshold, Range, Ratio, Attack and Release. The waveform takes the height the second row of knobs gave up.
- **Advanced** adds Hysteresis, Lookahead, Hold, SC HPF, SC LPF and Link, and the Flip, External and Listen switches.

Ratio stays in the simple view because it is what the expander is set by; as before, it's drawn dim in Gate mode, and Hysteresis dim in Expander mode.

The view only changes what's drawn. Every parameter stays the same in both views: hidden ones keep their values, keep shaping the sound, and stay automatable. Switching views never changes the audio, and the window keeps its size.

When a control the simple view hides is away from its default, the simple view says so in orange in the top bar ("Also set in Advanced: Hold, Lookahead, SC HPF"). Clicking that line opens the advanced view. `GateParams::hidden_changes` decides what counts. Hysteresis only counts in Gate mode, since the expander doesn't use it.

The view is saved with the session in a `#[persist = "advanced_view"]` field, not a parameter, so hosts don't list it among the automatable parameters.

## Considered Options

- **Hide the advanced controls behind a collapsible panel that grows the window:** hosts handle a plugin resizing itself unevenly, and the window size is the user's choice.
- **Reset the hidden controls when switching to simple:** switching views would change the sound, and switching back would lose settings.
- **A parameter for the view:** it would show up in the host's automation list, and automating a view makes no sense.
- **Ratio in the advanced view only:** the expander in the simple view would be stuck at whatever ratio was last set, with no way to change its main setting.
- **Open sessions saved before this change in the advanced view:** sessions don't record which view they were made in, so they can't be told apart from new instances. The hidden-settings warning covers them instead: a session that uses hold, lookahead or the sidechain opens in the simple view with those named.

## Consequences

- `advanced_view` is a saved identity like the parameter IDs: renaming it resets every saved session to the simple view.
- A new control has to be put in one view or the other. If it goes in the advanced view only, add it to `hidden_changes`.
- `simple_view_flags_hidden_controls_that_shape_the_sound` and `the_view_is_saved_with_the_session` cover the warning and the saving. How the views look still needs checking in a host or the standalone.
- The same pattern as Open Compressor's simple and advanced views, so the family behaves alike.
