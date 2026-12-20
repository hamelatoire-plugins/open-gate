# Open Gate

A free noise gate and downward expander plugin, in VST3 and CLAP formats (plus Audio Unit on
macOS), written in Rust with [nice-plug](https://codeberg.org/RustAudio/nice-plug) and egui.

<img src="docs/screenshots/simple.png" alt="Open Gate's simple view in Gate mode: drum hits open the gate and the noise between them is cut, with one row of knobs (threshold, range, ratio, attack, release), the open and close thresholds and the gain envelope over the waveform" width="720">

- **Simple and advanced views.** The simple view shows the mode and the five knobs most
  sounds need: Threshold, Range, Ratio, Attack and Release. The advanced view adds Hysteresis,
  Hold, Lookahead, the sidechain filters, Stereo Link, Flip and the sidechain switches. Hidden
  controls keep working, and the simple view names any that are changed, so nothing shapes the
  sound out of sight. The view is saved with the session.

<img src="docs/screenshots/advanced.png" alt="Open Gate's advanced view: two rows of knobs adding hysteresis, lookahead, hold, the sidechain high-pass and low-pass filters and stereo link, and the Flip, External and Listen switches" width="720">


- **Factory presets** in the header, in both views: Tight Kick, Snare with Room, Tom Bleed
  Cleanup, Vocal Noise Floor, Gentle Expander, Guitar Amp Hiss, Gated Reverb Chop and Duck
  Under Kick. A preset sets every control except External, Listen and Hum, goes through the host so
  it can be undone, and the menu shows "Custom" once you move a knob.
- **User presets** in the same menu: **Save** the current settings under a name, then load,
  or **Delete** them from the menu later. Each preset is a JSON file in
  `Documents\Hamelatoire\Open Gate\Presets` on Windows, `~/Documents/Hamelatoire/Open Gate/Presets`
  on Linux, and `~/Library/Audio/Presets/Hamelatoire/Open Gate/Presets` on macOS. The menu's
  Folder button opens it, and a file copied there shows up in the menu. Presets leave External
  Listen and Hum alone, like the factory presets. See [ADR 0015](docs/adr/0015-user-presets.md).
- **Gate** or **Expander** mode. The gate opens at the **Threshold** and closes again only
  below the close threshold, set by **Hysteresis** (0 to 24 dB under it), so it doesn't chatter
  on a level that hovers around the threshold. The expander turns the signal down by
  1:**Ratio** below the threshold (1:1 to 1:20).
- **Range** from 0 dB to −inf: how far a closed gate turns the signal down. Leave some level
  through for a natural-sounding gate on drums or vocals.
- **Attack** (0 to 100 ms), **Hold** (0 to 1 s) and **Release** (1 ms to 2 s). Hold keeps the
  gate open for a while after the signal falls, before the release starts.
- **Lookahead** up to 10 ms, so the gate is already open when a transient arrives. The plugin
  always reports 10 ms of latency to the host, whatever the knob says, so the track stays in
  time and the latency never changes under a session.
- **Sidechain**: switch to **External** to key the gate from another track routed to the
  plugin's sidechain input. The key goes through a high-pass and a low-pass filter (**SC HPF**,
  **SC LPF**), and **Listen** plays the filtered key so you can set them by ear.
- **Hum** (Off, 50 Hz, 60 Hz) notches mains hum out of what the gate hears, so hum can't hold
  it open. The audio is untouched.
- **Flip** turns it into a ducker: the signal drops by the range while the key is above the
  threshold.
- **Stereo Link** from 0% (each channel gates on its own) to 100% (both follow the louder one).
- A scrolling waveform of the last 5 seconds on a dB scale, with the input in grey and the
  output in blue, the open and close thresholds across it, the gain envelope in yellow and a
  strip showing when the gate was open. Beside it, an open/closed light, a gain meter and the
  latency.
- Drag the corner to resize the window. Drag a knob up or down to turn it, hold Shift for fine
  steps, and double-click to reset it. Middle-click the graph to pause it. From the keyboard, Tab to a
  knob, turn it with the arrows or Page Up and Page Down, and press Delete to reset it.
- **Updates**: an optional check for a newer release, off by default. When on, at most once a
  day, it asks GitHub for the latest release, and never downloads anything.

<img src="docs/screenshots/plugin-expander.png" alt="Open Gate in Expander mode at 1:2 with a -40 dB range and 5 ms of lookahead" width="720">

### Using the sidechain

Turn on **External**, then route the key track to the plugin's sidechain input in the host:
the sidechain selector on the device in Ableton Live and Bitwig, the Side Chain menu at the top
of the plug-in window in Logic, the plugin's pin connector (inputs 3 and 4) in Reaper, or the
sidechain button in the plugin header in Cubase and Studio One. With External on and nothing
routed, the gate stays closed.

## How it works

`src/dsp.rs` takes the key (the input, or the sidechain), filters it, and measures its level as
the highest peak of the last 10 ms. In Gate mode the level opens and closes the gate with
hysteresis. In Expander mode it gives a gain from the expansion curve. The gain moves towards
that target in a straight line in dB, through the whole range in the Attack or Release time,
and waits for the Hold time before it starts going down. The audio is delayed by 10 ms and the
key by 10 ms less the lookahead. `src/editor.rs` draws the waveform from columns of 5 ms that the
audio thread hands over without ever waiting for the editor, and nothing on the audio thread
allocates.

Decisions behind the design, and the alternatives that were turned down, are recorded in
[`docs/adr/`](docs/adr). Check there before changing how something works. An ADR marked
`proposed` isn't built on `main` yet.

## Building

```sh
cargo xtask bundle gate --release
```

This writes `target/bundled/OpenGate.vst3` and `OpenGate.clap`. On Windows, copy them to
`C:\Program Files\Common Files\VST3` and `C:\Program Files\Common Files\CLAP`, or use the
installer below.

Every push to `main` and every pull request is built for Windows, Linux and macOS (universal:
Apple Silicon and Intel) by `.github/workflows/build.yml`. The bundles are attached to each run
as artifacts. A pull request that only changes the website or documentation (`site/`, `docs/`,
`.claude/`, `.github/workflows/pages.yml` or any `.md` file) skips the build steps, so its
required checks pass at once.

The macOS build also has `OpenGate.component`, an Audio Unit for Logic, GarageBand and other
hosts that only load Audio Units. It's the CLAP wrapped with
[clap-wrapper](https://github.com/free-audio/clap-wrapper), with the CLAP inside it, so it works
on its own. To build it on a Mac, run `./au/build.sh` after
`cargo xtask bundle-universal gate --release`. CI checks it with Apple's `auval`.

There is also an AUv3, `OpenGate AUv3.app`, for hosts that load only AUv3: run
`./au/build-auv3.sh` (needs Xcode), then open the app once so macOS lists its extension. It is
sandboxed, so it keeps its user presets apart from the other formats.

The macOS builds aren't signed, so macOS blocks them at first. After copying them to
`~/Library/Audio/Plug-Ins/VST3`, `~/Library/Audio/Plug-Ins/CLAP` and
`~/Library/Audio/Plug-Ins/Components`, clear the quarantine flag with
`xattr -dr com.apple.quarantine` on each bundle.

There's also a standalone app:

```sh
cargo run --release --bin gate-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to gate it. If
WASAPI complains about the buffer size, pass `--sample-rate` and `--period-size` to match the
interface, such as `--sample-rate 44100 --period-size 1024`.

### Installing on Windows with the wizard

Download `open-gate-<version>-windows-setup.exe` from the
[latest release](https://github.com/hamelatoire-plugins/open-gate/releases/latest) and run it.
It asks for administrator rights, then has a checkbox for each format: VST3 goes to
`C:\Program Files\Common Files\VST3` and CLAP to `C:\Program Files\Common Files\CLAP`. Run it
again to update. The installer isn't signed, so SmartScreen may warn about it. Choose
"More info", then "Run anyway".

To build the installer yourself, install [Inno Setup](https://jrsoftware.org/isinfo.php) 6,
bundle the plugin, then run `installer/windows/build.ps1`:

```powershell
cargo xtask bundle gate --release
./installer/windows/build.ps1
```

It writes the installer to `target/installer/`.

### Installing on Linux with a package

Each release has a package for each distribution family, from the
[latest release](https://github.com/hamelatoire-plugins/open-gate/releases/latest):

- Debian and Ubuntu: `open-gate-<version>-linux-amd64.deb`, with `sudo apt install ./<file>`
- Fedora: `open-gate-<version>-linux-x86_64.rpm`, with `sudo dnf install ./<file>`
- Arch: `open-gate-<version>-linux-x86_64.pkg.tar.zst`, with `sudo pacman -U ./<file>`

The plugins go to `/usr/lib/vst3/OpenGate.vst3` and `/usr/lib/clap/OpenGate.clap`, where hosts
look by default. Installing needs root. Remove the plugin with the same package manager:
`sudo apt remove open-gate`, `sudo dnf remove open-gate` or `sudo pacman -R open-gate`.

Without root, copy the bundles into `~/.vst3` and `~/.clap` from the zip instead. Then your host
may list the plugin twice if the package is installed too.

To build the packages yourself, bundle the plugin, then run `./installer/linux/build.sh`. It
builds whichever of `dpkg-deb`, `rpmbuild` and `makepkg` is installed, and writes to
`target/installer/`. Run `makepkg` as a normal user. See
[ADR 0016](docs/adr/0016-linux-packages.md).

## Tests

```sh
cargo test --lib
```

The tests feed synthetic tones to the gate and check that hysteresis keeps it open between the
thresholds and closed when the level comes back between them, that Hold delays the release by
exactly the hold time, that a closed gate sits at the Range (and is silent at −inf), that the
expander matches `(level − threshold) × (ratio − 1)`, the attack and release ramps, that
lookahead delays the audio by the reported latency and opens before the transient, and that
Flip, the external key, stereo link, the sidechain filters and Listen do what they say. They
also check that every factory preset names real parameters in range, opens and closes without
NaNs, and is recognised until a knob moves.

## Releases

To publish a [release](https://github.com/hamelatoire-plugins/open-gate/releases), add a label
to the pull request before merging it:

| Label           | Example         |
| --------------- | --------------- |
| `release:patch` | 0.1.4 → 0.1.5   |
| `release:minor` | 0.1.4 → 0.2.0   |
| `release:major` | 0.1.4 → 1.0.0   |

A merge without one of these labels publishes nothing. The release has the VST3 and CLAP
bundles for Windows, Linux and macOS attached, the Audio Units in the macOS zip, the Windows and macOS
installers, and the Linux packages (.deb, .rpm and Arch). To publish a specific version, push a tag such as `v0.2.0`. See
[ADR 0009](docs/adr/0009-release-label-on-the-pull-request.md).

After a release, run `/update-website` in Claude Code. The skill in
`.claude/skills/update-website/` compares the site in `site/` with what the release contains,
then opens a pull request for whatever is out of date.

## Licence

GPL-3.0-or-later; see `COPYING`.
