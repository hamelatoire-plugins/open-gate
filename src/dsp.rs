//! The gate itself, with no plugin framework in it, so the tests can drive it sample by sample.
//!
//! Each sample goes through four stages:
//!
//! 1. The **key** (the main input, or the sidechain) runs through the sidechain high-pass and
//!    low-pass filters (after the optional mains-hum notches), then a peak detector that holds the highest level of the last
//!    [`DETECTOR_MS`].
//! 2. Stereo link blends each channel's level towards the loudest channel's.
//! 3. A **gain computer** turns the level into a target gain: in Gate mode 0 dB while open and
//!    the range while closed, with the close threshold below the open one (hysteresis); in
//!    Expander mode the downward expansion curve below the threshold, never below the range.
//! 4. The gain moves towards the target: up at the attack rate, down at the release rate, but
//!    only after it has wanted to go down for the hold time.
//!
//! The audio is always delayed by [`MAX_LOOKAHEAD_MS`] and the key by that minus the
//! lookahead, so the gate opens before a transient reaches the output and the latency never
//! changes with a control (ADR 0018).

/// The most channels the plugin processes.
pub const MAX_CHANNELS: usize = 2;
/// The longest lookahead. The audio is always delayed by this much (ADR 0018).
pub const MAX_LOOKAHEAD_MS: f32 = 10.0;
/// The peak detector reports the highest level of this much past key signal.
pub const DETECTOR_MS: f32 = 10.0;
/// The detector's window is kept as this many blocks, so its maximum is cheap to update.
const DETECTOR_BLOCKS: usize = 4;
/// The bottom of the Range control: at or below it, a closed gate is silent.
pub const RANGE_MIN_DB: f32 = -100.0;
/// Sidechain filter settings at or beyond these are off.
pub const HPF_OFF_HZ: f32 = 20.0;
pub const LPF_OFF_HZ: f32 = 20_000.0;
/// Levels below this count as silence.
const SILENCE_DB: f32 = -200.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Gate,
    Expander,
}

/// The mains hum the detector ignores (ADR 0022).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mains {
    Off,
    Fifty,
    Sixty,
}

impl Mains {
    fn hz(self) -> Option<f32> {
        match self {
            Mains::Off => None,
            Mains::Fifty => Some(50.0),
            Mains::Sixty => Some(60.0),
        }
    }
}

/// Everything the user sets, in plain units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub mode: Mode,
    /// The gate opens when the key rises to this level, in dBFS peak.
    pub threshold_db: f32,
    /// How far below the threshold the key must fall for the gate to close again, in dB.
    /// Gate mode only.
    pub hysteresis_db: f32,
    /// How far a closed gate turns the signal down, in dB (0 or less).
    pub range_db: f32,
    /// The expander's ratio, 1:ratio below the threshold. Expander mode only.
    pub ratio: f32,
    /// Time for the gain to rise through the whole range, in ms.
    pub attack_ms: f32,
    /// How long the gain stays put after the key falls, before it starts to release, in ms.
    pub hold_ms: f32,
    /// Time for the gain to fall through the whole range, in ms.
    pub release_ms: f32,
    /// How far ahead of the audio the gate hears the key, in ms.
    pub lookahead_ms: f32,
    /// Sidechain high-pass frequency; [`HPF_OFF_HZ`] or below is off.
    pub hpf_hz: f32,
    /// Sidechain low-pass frequency; [`LPF_OFF_HZ`] or above is off.
    pub lpf_hz: f32,
    /// Notches the mains frequency and its second harmonic out of the key.
    pub mains: Mains,
    /// Stereo link, from 0 (each channel on its own) to 1 (both follow the louder one).
    pub link: f32,
    /// Ducks instead of gating: turns the signal down while the key is above the threshold.
    pub flip: bool,
    /// Outputs the filtered key instead of the gated audio.
    pub listen: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::Gate,
            threshold_db: -40.0,
            hysteresis_db: 6.0,
            range_db: RANGE_MIN_DB,
            ratio: 2.0,
            attack_ms: 1.0,
            hold_ms: 20.0,
            release_ms: 100.0,
            lookahead_ms: 0.0,
            hpf_hz: HPF_OFF_HZ,
            lpf_hz: LPF_OFF_HZ,
            mains: Mains::Off,
            link: 1.0,
            flip: false,
            listen: false,
        }
    }
}

impl Settings {
    /// Where the gate closes again, in dBFS.
    pub fn close_threshold_db(&self) -> f32 {
        self.threshold_db - self.hysteresis_db.max(0.0)
    }
}

/// The expander's static curve: the gain in dB for a key level in dB, before attack and
/// release. Below the threshold every dB the key falls takes `ratio` dB off the output, so the
/// gain is `(level - threshold) * (ratio - 1)`, and never less than the range.
pub fn expander_gain_db(level_db: f32, threshold_db: f32, ratio: f32, range_db: f32) -> f32 {
    let range_db = range_db.min(0.0);
    if level_db >= threshold_db {
        0.0
    } else {
        ((level_db - threshold_db) * (ratio.max(1.0) - 1.0)).max(range_db)
    }
}

/// A gain in dB as a factor, where the bottom of the range is silence.
pub fn gain_of_db(db: f32) -> f32 {
    if db <= RANGE_MIN_DB {
        0.0
    } else {
        10f32.powf(db / 20.0)
    }
}

pub fn db_of_gain(gain: f32) -> f32 {
    if gain <= 0.0 {
        SILENCE_DB
    } else {
        (20.0 * gain.log10()).max(SILENCE_DB)
    }
}

/// The width of the mains notches.
const NOTCH_Q: f32 = 8.0;

/// A second-order filter (RBJ cookbook), in transposed direct form II.
#[derive(Debug, Clone, Copy, Default)]
struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
}

impl Biquad {
    fn set(&mut self, high_pass: bool, freq: f32, sample_rate: f32) {
        let w = std::f32::consts::TAU * (freq / sample_rate).min(0.49);
        let (sin, cos) = w.sin_cos();
        let alpha = sin / (2.0 * std::f32::consts::FRAC_1_SQRT_2);
        let a0 = 1.0 + alpha;
        let b = if high_pass {
            [(1.0 + cos) / 2.0, -(1.0 + cos), (1.0 + cos) / 2.0]
        } else {
            [(1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0]
        };
        self.b = b.map(|b| b / a0);
        self.a = [-2.0 * cos / a0, (1.0 - alpha) / a0];
    }

    /// A true notch at `freq`, narrow enough to leave its neighbours nearly untouched.
    fn set_notch(&mut self, freq: f32, sample_rate: f32) {
        let w = std::f32::consts::TAU * (freq / sample_rate).min(0.49);
        let (sin, cos) = w.sin_cos();
        let alpha = sin / (2.0 * NOTCH_Q);
        let a0 = 1.0 + alpha;
        self.b = [1.0 / a0, -2.0 * cos / a0, 1.0 / a0];
        self.a = [-2.0 * cos / a0, (1.0 - alpha) / a0];
    }

    fn process(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }

    fn reset(&mut self) {
        self.z = [0.0; 2];
    }
}

/// Holds the highest level of the last [`DETECTOR_MS`], kept as a few blocks.
#[derive(Debug, Clone, Copy, Default)]
struct PeakDetector {
    blocks: [f32; DETECTOR_BLOCKS],
    current: f32,
    filled: usize,
    next: usize,
}

impl PeakDetector {
    fn push(&mut self, x: f32, block_len: usize) -> f32 {
        self.current = self.current.max(x.abs());
        self.filled += 1;
        let level = self.blocks.iter().fold(self.current, |a, &b| a.max(b));
        if self.filled >= block_len {
            self.blocks[self.next] = self.current;
            self.next = (self.next + 1) % DETECTOR_BLOCKS;
            self.current = 0.0;
            self.filled = 0;
        }
        level
    }
}

/// One channel's state.
#[derive(Debug, Clone)]
struct Channel {
    /// Notches at the mains frequency and twice it.
    notches: [Biquad; 2],
    hpf: Biquad,
    lpf: Biquad,
    detector: PeakDetector,
    /// Whether the gate is open, for Gate mode's hysteresis.
    open: bool,
    /// The gain in dB before Flip, from the range up to 0.
    gain_db: f32,
    /// Samples of hold left.
    hold_left: usize,
    delay: Vec<f32>,
    /// The key, delayed by the latency minus the lookahead.
    key_delay: Vec<f32>,
}

/// What one sample did, for the display.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// The highest delayed input of the channels, before the gain.
    pub input: f32,
    /// The highest output of the channels.
    pub output: f32,
    /// The lowest gain applied to a channel, after Flip, in dB.
    pub gain_db: f32,
    /// The highest key level of the channels, in dBFS.
    pub key_db: f32,
    /// Whether the gate is open on any channel (the key is above the threshold, in Expander
    /// mode).
    pub open: bool,
}

pub struct Gate {
    sample_rate: f32,
    settings: Settings,
    channels: [Channel; MAX_CHANNELS],
    write: usize,
    /// The audio's delay, fixed by the sample rate.
    latency: usize,
    // Derived from the settings in `set()`.
    lookahead: usize,
    hold: usize,
    attack_step: f32,
    release_step: f32,
    block_len: usize,
    hpf_on: bool,
    lpf_on: bool,
}

impl Gate {
    /// Allocates everything, so nothing later does.
    pub fn new(sample_rate: f32) -> Self {
        let delay_len = (MAX_LOOKAHEAD_MS / 1000.0 * sample_rate).ceil() as usize + 1;
        let channel = Channel {
            notches: [Biquad::default(); 2],
            hpf: Biquad::default(),
            lpf: Biquad::default(),
            detector: PeakDetector::default(),
            open: false,
            gain_db: RANGE_MIN_DB,
            hold_left: 0,
            delay: vec![0.0; delay_len],
            key_delay: vec![0.0; delay_len],
        };
        let mut gate = Self {
            sample_rate,
            settings: Settings::default(),
            channels: [channel.clone(), channel],
            write: 0,
            latency: ((MAX_LOOKAHEAD_MS / 1000.0 * sample_rate).round() as usize).min(delay_len - 1),
            lookahead: 0,
            hold: 0,
            attack_step: 0.0,
            release_step: 0.0,
            block_len: ((DETECTOR_MS / 1000.0 * sample_rate) / DETECTOR_BLOCKS as f32).round().max(1.0)
                as usize,
            hpf_on: false,
            lpf_on: false,
        };
        let settings = gate.settings;
        gate.settings.hpf_hz = f32::NAN; // forces the filters to be computed
        gate.set(&settings);
        gate.reset();
        gate
    }

    /// The latency to report, in samples. It depends on the sample rate alone, so a control
    /// never changes it while the plugin is active (ADR 0018).
    pub fn latency(&self) -> usize {
        self.latency
    }

    /// The lookahead in samples.
    fn lookahead_samples(&self, settings: &Settings) -> usize {
        ((settings.lookahead_ms.clamp(0.0, MAX_LOOKAHEAD_MS) / 1000.0 * self.sample_rate).round() as usize)
            .min(self.latency)
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Takes new settings. Cheap when nothing changed, so call it every block.
    pub fn set(&mut self, settings: &Settings) {
        if *settings == self.settings {
            return;
        }
        let old = self.settings;
        self.settings = *settings;
        let sr = self.sample_rate;
        self.lookahead = self.lookahead_samples(settings);
        self.hold = (settings.hold_ms.max(0.0) / 1000.0 * sr).round() as usize;
        // The gain ramps linearly in dB, crossing the whole range in the attack or release time.
        let span = (-settings.range_db).max(1.0);
        let step = |ms: f32| {
            let samples = ms / 1000.0 * sr;
            if samples < 1.0 {
                f32::INFINITY
            } else {
                span / samples
            }
        };
        self.attack_step = step(settings.attack_ms);
        self.release_step = step(settings.release_ms);
        self.hpf_on = settings.hpf_hz > HPF_OFF_HZ;
        self.lpf_on = settings.lpf_hz < LPF_OFF_HZ;
        let hpf_changed = settings.hpf_hz != old.hpf_hz;
        let lpf_changed = settings.lpf_hz != old.lpf_hz;
        let mains_changed = settings.mains != old.mains;
        for channel in &mut self.channels {
            if let (true, Some(hz)) = (mains_changed, settings.mains.hz()) {
                for (n, notch) in channel.notches.iter_mut().enumerate() {
                    notch.set_notch(hz * (n + 1) as f32, sr);
                    notch.reset();
                }
            }
            if hpf_changed {
                channel.hpf.set(true, settings.hpf_hz.max(HPF_OFF_HZ), sr);
            }
            if lpf_changed {
                channel.lpf.set(false, settings.lpf_hz.min(LPF_OFF_HZ), sr);
            }
            channel.gain_db = channel.gain_db.clamp(settings.range_db.min(0.0), 0.0);
        }
    }

    pub fn reset(&mut self) {
        let floor = self.settings.range_db.min(0.0);
        for channel in &mut self.channels {
            channel.notches.iter_mut().for_each(Biquad::reset);
            channel.hpf.reset();
            channel.lpf.reset();
            channel.detector = PeakDetector::default();
            channel.open = false;
            channel.gain_db = floor;
            channel.hold_left = 0;
            channel.delay.fill(0.0);
            channel.key_delay.fill(0.0);
        }
        self.write = 0;
    }

    /// Processes one sample of each channel in place. `key` is the signal the gate listens to,
    /// one sample per channel of `audio` (pass the audio itself for no sidechain).
    pub fn process(&mut self, audio: &mut [f32], key: &[f32]) -> Frame {
        let n = audio.len().min(MAX_CHANNELS);
        let s = self.settings;
        let close_db = s.close_threshold_db();
        let floor = s.range_db.min(0.0);

        let len = self.channels[0].delay.len();
        let skew_read = (self.write + len - (self.latency - self.lookahead)) % len;

        // The key's level per channel, then linked.
        let mut filtered = [0.0; MAX_CHANNELS];
        let mut levels = [0.0f32; MAX_CHANNELS];
        for c in 0..n {
            let channel = &mut self.channels[c];
            channel.key_delay[self.write] = key[c.min(key.len().saturating_sub(1))];
            let mut x = channel.key_delay[skew_read];
            if s.mains != Mains::Off {
                for notch in &mut channel.notches {
                    x = notch.process(x);
                }
            }
            if self.hpf_on {
                x = channel.hpf.process(x);
            }
            if self.lpf_on {
                x = channel.lpf.process(x);
            }
            filtered[c] = x;
            levels[c] = channel.detector.push(x, self.block_len);
        }
        let loudest = levels[..n].iter().fold(0.0f32, |a, &b| a.max(b));
        let link = s.link.clamp(0.0, 1.0);

        // Listening, the filtered key in the delay line was already delayed on its way in.
        let delay = if s.listen { self.lookahead } else { self.latency };
        let read = (self.write + len - delay) % len;
        let mut frame = Frame {
            input: 0.0,
            output: 0.0,
            gain_db: 0.0,
            key_db: SILENCE_DB,
            open: false,
        };
        for c in 0..n {
            let channel = &mut self.channels[c];
            let level_db = db_of_gain(levels[c] + link * (loudest - levels[c]));

            let target = match s.mode {
                Mode::Gate => {
                    if level_db >= s.threshold_db {
                        channel.open = true;
                    } else if level_db < close_db {
                        channel.open = false;
                    }
                    if channel.open {
                        0.0
                    } else {
                        floor
                    }
                }
                Mode::Expander => {
                    channel.open = level_db >= s.threshold_db;
                    expander_gain_db(level_db, s.threshold_db, s.ratio, floor)
                }
            };

            if target >= channel.gain_db {
                channel.hold_left = self.hold;
                channel.gain_db = (channel.gain_db + self.attack_step).min(target);
            } else if channel.hold_left > 0 {
                channel.hold_left -= 1;
            } else {
                channel.gain_db = (channel.gain_db - self.release_step).max(target);
            }

            let gain_db = if s.flip { floor - channel.gain_db } else { channel.gain_db };

            channel.delay[self.write] = if s.listen { filtered[c] } else { audio[c] };
            let delayed = channel.delay[read];
            let out = if s.listen { delayed } else { delayed * gain_of_db(gain_db) };
            audio[c] = out;

            frame.input = frame.input.max(delayed.abs());
            frame.output = frame.output.max(out.abs());
            frame.gain_db = if c == 0 { gain_db } else { frame.gain_db.min(gain_db) };
            frame.key_db = frame.key_db.max(level_db);
            frame.open |= channel.open;
        }
        self.write = (self.write + 1) % len;
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn ms(ms: f32) -> usize {
        (ms / 1000.0 * SR).round() as usize
    }

    fn amp(db: f32) -> f32 {
        10f32.powf(db / 20.0)
    }

    /// A 1 kHz sine at `db` dBFS peak. 48 samples per cycle, so the peak lands on a sample.
    fn sine(db: f32, i: usize) -> f32 {
        amp(db) * (std::f32::consts::TAU * 1000.0 * i as f32 / SR + std::f32::consts::FRAC_PI_2).sin()
    }

    fn fast() -> Settings {
        Settings {
            attack_ms: 0.0,
            hold_ms: 0.0,
            release_ms: 0.0,
            ..Settings::default()
        }
    }

    /// Runs a mono sine through the gate, one level per segment, and returns the gain in dB at
    /// the end of each segment and whether the gate was open.
    fn run(gate: &mut Gate, segments: &[(f32, f32)]) -> Vec<(f32, bool)> {
        let mut i = 0;
        let mut results = Vec::new();
        for &(db, length_ms) in segments {
            let mut last = None;
            for _ in 0..ms(length_ms) {
                let x = sine(db, i);
                let mut audio = [x];
                let frame = gate.process(&mut audio, &[x]);
                last = Some((frame.gain_db, frame.open));
                i += 1;
            }
            results.push(last.unwrap());
        }
        results
    }

    #[test]
    fn hysteresis_keeps_the_gate_open_between_the_thresholds() {
        let mut gate = Gate::new(SR);
        gate.set(&Settings {
            threshold_db: -20.0,
            hysteresis_db: 10.0,
            range_db: -60.0,
            ..fast()
        });
        let states: Vec<bool> = run(
            &mut gate,
            &[(-40.0, 50.0), (-25.0, 50.0), (-15.0, 50.0), (-25.0, 50.0), (-35.0, 50.0), (-25.0, 50.0)],
        )
        .into_iter()
        .map(|(_, open)| open)
        .collect();
        // Closed, stays closed between the thresholds, opens above -20, stays open down to -30,
        // closes below it, and stays closed when the level comes back between them.
        assert_eq!(states, [false, false, true, true, false, false]);
    }

    #[test]
    fn without_hysteresis_the_gate_closes_just_below_the_threshold() {
        let mut gate = Gate::new(SR);
        gate.set(&Settings { threshold_db: -20.0, hysteresis_db: 0.0, ..fast() });
        let states: Vec<bool> = run(&mut gate, &[(-15.0, 50.0), (-21.0, 50.0)])
            .into_iter()
            .map(|(_, open)| open)
            .collect();
        assert_eq!(states, [true, false]);
    }

    /// The sample at which the gain first falls after loud input stops at `stop`.
    fn closing_sample(hold_ms: f32) -> usize {
        let mut gate = Gate::new(SR);
        gate.set(&Settings { threshold_db: -30.0, range_db: -60.0, hold_ms, ..fast() });
        let stop = ms(100.0);
        for i in 0..ms(400.0) {
            let x = if i < stop { sine(-6.0, i) } else { 0.0 };
            let frame = gate.process(&mut [x], &[x]);
            if i > stop && frame.gain_db < 0.0 {
                return i;
            }
        }
        panic!("the gate never closed");
    }

    #[test]
    fn hold_delays_the_release_by_the_hold_time() {
        let without = closing_sample(0.0);
        // Without hold, the gate closes once the detector's window has passed, in output time.
        let stop = ms(100.0) + ms(MAX_LOOKAHEAD_MS);
        assert!(without - stop <= ms(DETECTOR_MS) + 1, "closed {} samples late", without - stop);
        for hold in [5.0, 50.0, 250.0] {
            let with = closing_sample(hold);
            assert_eq!(with - without, ms(hold), "hold {hold} ms");
        }
    }

    #[test]
    fn a_closed_gate_turns_the_signal_down_by_the_range() {
        for range in [-6.0, -30.0, -80.0] {
            let mut gate = Gate::new(SR);
            gate.set(&Settings { threshold_db: -20.0, range_db: range, ..fast() });
            let mut peak_in = 0.0f32;
            let mut peak_out = 0.0f32;
            for i in 0..ms(100.0) {
                let x = sine(-40.0, i);
                let mut audio = [x];
                gate.process(&mut audio, &[x]);
                if i > ms(50.0) {
                    peak_in = peak_in.max(x.abs());
                    peak_out = peak_out.max(audio[0].abs());
                }
            }
            let reduction = db_of_gain(peak_out) - db_of_gain(peak_in);
            assert!((reduction - range).abs() < 0.01, "range {range}: {reduction} dB");
        }
    }

    #[test]
    fn the_bottom_of_the_range_is_silence() {
        let mut gate = Gate::new(SR);
        gate.set(&Settings { threshold_db: -20.0, range_db: RANGE_MIN_DB, ..fast() });
        for i in 0..ms(50.0) {
            let x = sine(-40.0, i);
            let mut audio = [x];
            gate.process(&mut audio, &[x]);
            assert_eq!(audio[0], 0.0);
        }
    }

    #[test]
    fn the_expander_follows_its_formula() {
        for (ratio, threshold, level) in [(2.0, -20.0, -26.0), (3.0, -20.0, -30.0), (4.0, -30.0, -32.5), (1.5, -10.0, -40.0)] {
            let mut gate = Gate::new(SR);
            gate.set(&Settings {
                mode: Mode::Expander,
                threshold_db: threshold,
                ratio,
                range_db: -80.0,
                ..fast()
            });
            let mut peak_in = 0.0f32;
            let mut peak_out = 0.0f32;
            for i in 0..ms(100.0) {
                let x = sine(level, i);
                let mut audio = [x];
                gate.process(&mut audio, &[x]);
                if i > ms(50.0) {
                    peak_in = peak_in.max(x.abs());
                    peak_out = peak_out.max(audio[0].abs());
                }
            }
            let gain = db_of_gain(peak_out) - db_of_gain(peak_in);
            let expected = (level - threshold) * (ratio - 1.0);
            assert!((gain - expected).abs() < 0.05, "1:{ratio} at {level} dB: {gain} dB, expected {expected}");
        }
    }

    #[test]
    fn the_expander_stops_at_the_range_and_passes_signal_above_the_threshold() {
        assert_eq!(expander_gain_db(-10.0, -20.0, 4.0, -40.0), 0.0);
        assert_eq!(expander_gain_db(-35.0, -20.0, 4.0, -40.0), -40.0);
        assert_eq!(expander_gain_db(-25.0, -20.0, 1.0, -40.0), 0.0);
    }

    #[test]
    fn attack_and_release_ramp_through_the_range() {
        let mut gate = Gate::new(SR);
        gate.set(&Settings {
            threshold_db: -30.0,
            range_db: -40.0,
            attack_ms: 10.0,
            release_ms: 100.0,
            hold_ms: 0.0,
            ..Settings::default()
        });
        let mut gains = Vec::new();
        for i in 0..ms(300.0) {
            let x = if i < ms(100.0) { sine(-6.0, i) } else { 0.0 };
            gains.push(gate.process(&mut [x], &[x]).gain_db);
        }
        // Halfway through the attack, halfway up the range.
        let delay = ms(MAX_LOOKAHEAD_MS);
        assert!((gains[delay + ms(5.0) - 1] + 20.0).abs() < 0.1, "{}", gains[delay + ms(5.0) - 1]);
        assert_eq!(gains[delay + ms(10.0)], 0.0);
        // The release starts once the detector lets go, and takes the release time.
        let start = gains.iter().rposition(|&g| g == 0.0).unwrap();
        assert!((gains[start + ms(50.0)] + 20.0).abs() < 0.1);
        assert_eq!(gains[start + ms(100.0) + 1], -40.0);
    }

    #[test]
    fn lookahead_delays_the_audio_and_opens_before_the_transient() {
        let mut gate = Gate::new(SR);
        let settings = Settings {
            threshold_db: -30.0,
            range_db: -60.0,
            attack_ms: 2.0,
            lookahead_ms: 5.0,
            ..Settings::default()
        };
        gate.set(&settings);
        assert_eq!(gate.latency(), 480);
        let start = 1000;
        let mut out = Vec::new();
        for i in 0..2000 {
            let x = if i >= start { 0.5 } else { 0.0 };
            let mut audio = [x];
            gate.process(&mut audio, &[x]);
            out.push(audio[0]);
        }
        // Nothing before the delayed transient, and the gate is already fully open when it lands.
        assert!(out[..start + 480].iter().all(|&y| y == 0.0));
        assert_eq!(out[start + 480], 0.5);
    }

    #[test]
    fn flip_ducks_while_the_key_is_loud() {
        let mut gate = Gate::new(SR);
        gate.set(&Settings { threshold_db: -20.0, range_db: -30.0, flip: true, ..fast() });
        let results = run(&mut gate, &[(-40.0, 50.0), (-6.0, 50.0), (-40.0, 50.0)]);
        let gains: Vec<f32> = results.iter().map(|&(g, _)| g).collect();
        assert_eq!(gains, [0.0, -30.0, 0.0]);
    }

    #[test]
    fn an_external_key_opens_the_gate() {
        let mut gate = Gate::new(SR);
        gate.set(&Settings { threshold_db: -20.0, range_db: -60.0, ..fast() });
        let mut out = 0.0f32;
        for i in 0..ms(50.0) {
            let mut audio = [sine(-40.0, i)];
            let key = [sine(-6.0, i)];
            gate.process(&mut audio, &key);
            out = out.max(audio[0].abs());
        }
        assert!((db_of_gain(out) + 40.0).abs() < 0.01);
    }

    #[test]
    fn stereo_link_opens_the_quiet_channel_with_the_loud_one() {
        for (link, expected) in [(0.0, -60.0), (1.0, 0.0)] {
            let mut gate = Gate::new(SR);
            gate.set(&Settings { threshold_db: -20.0, range_db: -60.0, link, ..fast() });
            let mut right_gain = 0.0;
            for i in 0..ms(50.0) {
                let input = [sine(-6.0, i), sine(-40.0, i)];
                let mut audio = input;
                gate.process(&mut audio, &input);
                right_gain = db_of_gain(audio[1].abs()) - db_of_gain(input[1].abs());
            }
            assert!((right_gain - expected).abs() < 0.01, "link {link}: {right_gain}");
        }
    }

    #[test]
    fn the_sidechain_high_pass_keeps_low_notes_from_opening_the_gate() {
        let mut gate = Gate::new(SR);
        gate.set(&Settings { threshold_db: -20.0, hpf_hz: 2000.0, ..fast() });
        let mut opened = false;
        for i in 0..ms(200.0) {
            let x = 0.5 * (std::f32::consts::TAU * 60.0 * i as f32 / SR).sin();
            opened |= gate.process(&mut [x], &[x]).open;
        }
        assert!(!opened);
    }

    #[test]
    fn the_latency_is_the_same_whatever_the_controls_do() {
        let mut gate = Gate::new(SR);
        for (lookahead_ms, listen) in [(0.0, false), (10.0, false), (3.0, true)] {
            gate.set(&Settings { lookahead_ms, listen, ..fast() });
            assert_eq!(gate.latency(), ms(MAX_LOOKAHEAD_MS));
        }
    }

    /// Whether mains hum with a second harmonic lets the gate close again after a loud tone.
    fn open_after_the_tone(mains: Mains, hz: f32) -> bool {
        let mut gate = Gate::new(SR);
        gate.set(&Settings { threshold_db: -45.0, mains, ..fast() });
        let mut open = false;
        for i in 0..ms(1000.0) {
            let t = i as f32 / SR;
            let hum = amp(-42.0)
                * ((std::f32::consts::TAU * hz * t).sin() + 0.3 * (std::f32::consts::TAU * 2.0 * hz * t).sin());
            let tone = if i < ms(200.0) { sine(-6.0, i) } else { 0.0 };
            open = gate.process(&mut [hum + tone], &[hum + tone]).open;
        }
        open
    }

    #[test]
    fn the_mains_filter_lets_the_gate_close_over_hum() {
        for (mains, hz) in [(Mains::Fifty, 50.0), (Mains::Sixty, 60.0)] {
            assert!(open_after_the_tone(Mains::Off, hz), "{hz} Hz hum should hold it open unfiltered");
            assert!(!open_after_the_tone(mains, hz), "{hz} Hz hum still holds it open");
        }
    }

    #[test]
    fn listen_outputs_the_filtered_key() {
        let mut gate = Gate::new(SR);
        gate.set(&Settings { threshold_db: 0.0, listen: true, lpf_hz: 500.0, ..fast() });
        let mut peak = 0.0f32;
        for i in 0..ms(100.0) {
            let x = sine(-6.0, i);
            let mut audio = [0.0];
            gate.process(&mut audio, &[x]);
            if i > ms(50.0) {
                peak = peak.max(audio[0].abs());
            }
        }
        // The 1 kHz key comes through the 500 Hz low-pass about 12 dB down, ungated.
        let db = db_of_gain(peak);
        assert!((-20.0..-16.0).contains(&db), "{db}");
    }
}
