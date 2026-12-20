# Open Gate

A noise gate and downward expander plugin (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui, with a sidechain input, hysteresis, hold, lookahead, a ducking (Flip) mode and factory presets. `README.md` covers the features, how to build it and the release process. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Layout

- `src/dsp.rs`: the gate itself, free of the plugin framework, and its tests.
- `src/lib.rs`: parameters, audio layouts with the sidechain bus, latency reporting, and the history the editor draws.
- `src/editor.rs`: the egui window: knobs, the scrolling waveform with thresholds and gain envelope, the open/closed light, and the simple and advanced views (ADR 0012). A new control goes in one view or the other; an advanced-only one also goes in `GateParams::hidden_changes`.
- `src/presets.rs`: the factory presets and the menu's logic (ADR 0013). A new parameter goes back to its default when a preset is applied; give it a value in the presets that need one, or add it to `KEPT` if presets should leave it alone.
- `src/update_check.rs`: the opt-in update notice (ADR 0017). `src/accessibility.rs`: keyboard steps and colour checks (ADR 0021). `src/host_tests.rs`: block-size and sample-rate checks (ADR 0019).
- `src/user_presets.rs`: user presets as JSON files, copied unchanged from Open Lo-fi (ADR 0015). Don't edit it here: a fix goes to Open Lo-fi first and is copied to every plugin.
- `installer/`: the Windows wizard (`windows/`, ADR 0010), and the Linux packages (`linux/build.sh`: .deb, .rpm and Arch, system-wide, ADR 0016).

## Commands

```sh
cargo test --lib                      # gate behaviour tests on synthetic signals
cargo xtask bundle gate --release     # target/bundled/OpenGate.vst3 and .clap
cargo run --release --bin gate-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the DSP.

## Rules the code depends on

- **Real-time safe `process`:** `Gate::new` allocates the delay lines for the longest lookahead, and nothing on the audio thread allocates after that. The editor's history is only ever `try_lock`ed there. `assert_process_allocs` fails debug builds that allocate in `process`, so test with a debug build after touching that path.
- **Latency is fixed:** the audio is always delayed by the longest lookahead, and only `activate` calls `set_latency_samples` (ADR 0018). No parameter may change the latency.
- **User presets are files:** they live in the user's Documents folder (`~/Library/Audio/Presets` on macOS) under `Hamelatoire/Open Gate/Presets`, and `user_preset` is a persisted field (`user-preset`, ADR 0015). Keep the plugin name, since it names the folder.
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, the `Mode` variant `#[id]`s, the `advanced_view` persist key (ADR 0012), `CLAP_ID`, `VST3_CLASS_ID`, the AU's manufacturer and subtype codes (`Hmlt`, `Gate`, and `Gat3` for the AUv3) and bundle identifiers in `au/CMakeLists.txt` (ADRs 0011 and 0020), the installer's `AppId` (ADR 0010) and the macOS package identifiers (ADR 0014), and the Linux package names (ADR 0016). Renaming one breaks every saved session or install, so add new ones beside the old ones.
- **GPL-3.0-or-later:** the project's licence (ADR 0002). A new dependency needs a GPL-compatible licence.

## Pull requests

- `main` only accepts pull requests, and a ruleset requires the checks `Build windows`, `Build linux` and `Build macos-universal` by name. Renaming the build job in `.github/workflows/build.yml` means updating the ruleset.
- A merged pull request publishes a release only when it has a `release:patch`, `release:minor` or `release:major` label (ADR 0009). Leave the label to the user unless they name one.
- Commit with the GitHub noreply address. The repository is public, so personal email addresses, local paths and credentials stay out of commits.
- Stage files by exact path.
- Show visible changes with screenshots in the pull request description. For changes with nothing visible, say so instead.
- After a release, `/update-website` brings `site/` up to date with it.
