use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, RwLock};

pub mod dsp;
mod editor;
pub mod user_presets;
pub mod presets;
pub mod update_check;
#[cfg(test)]
mod host_tests;
pub mod accessibility;

use dsp::{Gate, Settings, HPF_OFF_HZ, LPF_OFF_HZ, MAX_CHANNELS, MAX_LOOKAHEAD_MS, RANGE_MIN_DB};

/// The display's history is made of columns, this many per second.
pub const COLUMNS_PER_SECOND: f32 = 200.0;
/// How many columns the history keeps: a little more than the widest display shows.
pub const HISTORY_COLUMNS: usize = 2048;
/// Columns the audio thread can hold while the editor has the history locked.
const PENDING_COLUMNS: usize = 512;

/// A slice of time on the display.
#[derive(Debug, Clone, Copy, Default)]
pub struct Column {
    /// The highest input sample, as a gain, delayed by the lookahead like the output.
    pub input: f32,
    /// The highest output sample.
    pub output: f32,
    /// The lowest gain applied, in dB.
    pub gain_db: f32,
    /// The highest key level, in dBFS.
    pub key_db: f32,
    pub open: bool,
}

/// A ring of columns, oldest overwritten first.
pub struct History {
    pub columns: Vec<Column>,
    /// Where the next column goes.
    pub next: usize,
    /// How many columns were ever written, so the editor knows how many are new.
    pub written: u64,
}

/// What the audio thread hands to the editor.
pub struct Shared {
    /// The audio thread only ever `try_lock`s this.
    pub history: Mutex<History>,
    pub open: AtomicBool,
    pub gain_db: AtomicF32,
    pub latency: AtomicU32,
    pub sample_rate: AtomicF32,
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    #[id = "gate"]
    #[name = "Gate"]
    Gate,
    #[id = "expander"]
    #[name = "Expander"]
    Expander,
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mains {
    #[id = "off"]
    #[name = "Off"]
    Off,
    #[id = "50hz"]
    #[name = "50 Hz"]
    Fifty,
    #[id = "60hz"]
    #[name = "60 Hz"]
    Sixty,
}

#[derive(Params)]
pub struct GateParams {
    /// Whether the editor shows every control or only the main ones (ADR 0012). Saved with
    /// the session but not a parameter: it changes nothing in the sound.
    #[persist = "advanced_view"]
    pub advanced_view: Arc<AtomicBool>,

    /// The user preset last loaded or saved, so the menu still shows it after the editor or
    /// the project is reopened (ADR 0016).
    #[persist = "user-preset"]
    pub user_preset: Arc<RwLock<String>>,

    #[id = "mode"]
    pub mode: EnumParam<Mode>,

    /// The gate opens when the key rises to this level.
    #[id = "threshold"]
    pub threshold: FloatParam,

    /// How far below the threshold the gate closes again.
    #[id = "hysteresis"]
    pub hysteresis: FloatParam,

    /// How far a closed gate turns the signal down.
    #[id = "range"]
    pub range: FloatParam,

    /// The expander's ratio.
    #[id = "ratio"]
    pub ratio: FloatParam,

    #[id = "attack"]
    pub attack: FloatParam,

    #[id = "hold"]
    pub hold: FloatParam,

    #[id = "release"]
    pub release: FloatParam,

    #[id = "lookahead"]
    pub lookahead: FloatParam,

    /// Listen to the sidechain input instead of the main input.
    #[id = "external"]
    pub external: BoolParam,

    #[id = "sc_hpf"]
    pub sc_hpf: FloatParam,

    #[id = "sc_lpf"]
    pub sc_lpf: FloatParam,

    /// Keeps mains hum from holding the gate open (ADR 0022).
    #[id = "sc_mains"]
    pub sc_mains: EnumParam<Mains>,

    /// Output the filtered key instead of the gated audio.
    #[id = "listen"]
    pub listen: BoolParam,

    /// Duck instead of gate.
    #[id = "flip"]
    pub flip: BoolParam,

    #[id = "link"]
    pub link: FloatParam,
}

fn format_range(db: f32) -> String {
    if db <= RANGE_MIN_DB {
        "-inf dB".to_owned()
    } else {
        format!("{db:.1} dB")
    }
}

/// Reads what `format_range` writes, and a bare number.
fn parse_range(text: &str) -> Option<f32> {
    let text = text.trim().trim_end_matches("dB").trim();
    if text.eq_ignore_ascii_case("-inf") {
        Some(RANGE_MIN_DB)
    } else {
        text.parse().ok()
    }
}

/// Reads what `format_hz` writes: Off, "800 Hz" or "1.50 kHz".
fn parse_hz(off: f32) -> Arc<dyn Fn(&str) -> Option<f32> + Send + Sync> {
    Arc::new(move |text| {
        let text = text.trim();
        if text.eq_ignore_ascii_case("off") {
            return Some(off);
        }
        let lower = text.to_ascii_lowercase();
        match lower.strip_suffix("khz") {
            Some(khz) => khz.trim().parse::<f32>().ok().map(|k| k * 1000.0),
            None => lower.trim_end_matches("hz").trim().parse().ok(),
        }
    })
}

fn format_hz(off: f32) -> Arc<dyn Fn(f32) -> String + Send + Sync> {
    Arc::new(move |hz| {
        if hz == off {
            "Off".to_owned()
        } else if hz >= 1000.0 {
            format!("{:.2} kHz", hz / 1000.0)
        } else {
            format!("{hz:.0} Hz")
        }
    })
}

fn format_ms(ms: f32) -> String {
    if ms < 10.0 {
        format!("{ms:.2} ms")
    } else if ms < 100.0 {
        format!("{ms:.1} ms")
    } else {
        format!("{ms:.0} ms")
    }
}

fn time(name: &str, default: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(
        name,
        default,
        FloatRange::Skewed { min, max, factor: FloatRange::skew_factor(-2.0) },
    )
    .with_value_to_string(Arc::new(format_ms))
    .with_string_to_value(Arc::new(|s| s.trim().trim_end_matches("ms").trim().parse().ok()))
}

impl Default for GateParams {
    fn default() -> Self {
        Self {
            advanced_view: Arc::new(AtomicBool::new(false)),
            user_preset: Arc::new(RwLock::new(String::new())),
            mode: EnumParam::new("Mode", Mode::Gate),
            threshold: FloatParam::new("Threshold", -40.0, FloatRange::Linear { min: -80.0, max: 0.0 })
                .with_step_size(0.1)
                .with_unit(" dB"),
            hysteresis: FloatParam::new("Hysteresis", 6.0, FloatRange::Linear { min: 0.0, max: 24.0 })
                .with_step_size(0.1)
                .with_unit(" dB"),
            range: FloatParam::new(
                "Range",
                RANGE_MIN_DB,
                FloatRange::Skewed { min: RANGE_MIN_DB, max: 0.0, factor: FloatRange::skew_factor(1.0) },
            )
            .with_step_size(0.1)
            .with_value_to_string(Arc::new(format_range))
            .with_string_to_value(Arc::new(parse_range)),
            ratio: FloatParam::new(
                "Ratio",
                2.0,
                FloatRange::Skewed { min: 1.0, max: 20.0, factor: FloatRange::skew_factor(-1.5) },
            )
            .with_step_size(0.01)
            .with_value_to_string(Arc::new(|r| format!("1:{r:.2}")))
            .with_string_to_value(Arc::new(|s| s.trim().trim_start_matches("1:").parse().ok())),
            attack: time("Attack", 1.0, 0.0, 100.0),
            hold: time("Hold", 20.0, 0.0, 1000.0),
            release: time("Release", 100.0, 1.0, 2000.0),
            lookahead: FloatParam::new("Lookahead", 0.0, FloatRange::Linear { min: 0.0, max: MAX_LOOKAHEAD_MS })
                .with_step_size(0.1)
                .with_unit(" ms"),
            external: BoolParam::new("External Sidechain", false),
            sc_hpf: FloatParam::new(
                "Sidechain High-Pass",
                HPF_OFF_HZ,
                FloatRange::Skewed { min: HPF_OFF_HZ, max: 4000.0, factor: FloatRange::skew_factor(-2.0) },
            )
            .with_step_size(1.0)
            .with_value_to_string(format_hz(HPF_OFF_HZ))
            .with_string_to_value(parse_hz(HPF_OFF_HZ)),
            sc_lpf: FloatParam::new(
                "Sidechain Low-Pass",
                LPF_OFF_HZ,
                FloatRange::Skewed { min: 200.0, max: LPF_OFF_HZ, factor: FloatRange::skew_factor(-2.0) },
            )
            .with_step_size(1.0)
            .with_value_to_string(format_hz(LPF_OFF_HZ))
            .with_string_to_value(parse_hz(LPF_OFF_HZ)),
            sc_mains: EnumParam::new("Mains Filter", Mains::Off),
            listen: BoolParam::new("Listen to Sidechain", false),
            flip: BoolParam::new("Flip", false),
            link: FloatParam::new("Stereo Link", 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
        }
    }
}

impl GateParams {
    /// The names of the controls only the advanced view shows that are away from their
    /// defaults, so the simple view can say that something it hides is shaping the sound.
    /// Hysteresis only counts in Gate mode, since the expander doesn't use it.
    pub fn hidden_changes(&self) -> Vec<&'static str> {
        fn changed<P: Param>(param: &P) -> bool {
            param.unmodulated_normalized_value() != param.default_normalized_value()
        }
        let gate = self.mode.value() == Mode::Gate;
        [
            ("Hysteresis", gate && changed(&self.hysteresis)),
            ("Hold", changed(&self.hold)),
            ("Lookahead", changed(&self.lookahead)),
            ("External", changed(&self.external)),
            ("SC HPF", changed(&self.sc_hpf)),
            ("SC LPF", changed(&self.sc_lpf)),
            ("Mains", self.sc_mains.value() != Mains::Off),
            ("Listen", changed(&self.listen)),
            ("Flip", changed(&self.flip)),
            ("Link", changed(&self.link)),
        ]
        .into_iter()
        .filter_map(|(name, changed)| changed.then_some(name))
        .collect()
    }

    /// The parameters as the gate takes them.
    pub fn settings(&self) -> Settings {
        Settings {
            mode: match self.mode.value() {
                Mode::Gate => dsp::Mode::Gate,
                Mode::Expander => dsp::Mode::Expander,
            },
            threshold_db: self.threshold.value(),
            hysteresis_db: self.hysteresis.value(),
            range_db: self.range.value(),
            ratio: self.ratio.value(),
            attack_ms: self.attack.value(),
            hold_ms: self.hold.value(),
            release_ms: self.release.value(),
            lookahead_ms: self.lookahead.value(),
            hpf_hz: self.sc_hpf.value(),
            lpf_hz: self.sc_lpf.value(),
            mains: match self.sc_mains.value() {
                Mains::Off => dsp::Mains::Off,
                Mains::Fifty => dsp::Mains::Fifty,
                Mains::Sixty => dsp::Mains::Sixty,
            },
            link: self.link.value(),
            flip: self.flip.value(),
            listen: self.listen.value(),
        }
    }
}

pub struct GatePlugin {
    params: Arc<GateParams>,
    shared: Arc<Shared>,
    editor_state: Arc<EguiEditorState>,

    /// Created in `activate()`, once the sample rate is known.
    gate: Option<Gate>,
    column_len: usize,
    /// The column being filled, and how many samples it has.
    column: Column,
    column_filled: usize,
    /// Columns waiting for the editor to let go of the history.
    pending: Vec<Column>,
}

impl Default for GatePlugin {
    fn default() -> Self {
        let plugin = Self {
            params: Arc::new(GateParams::default()),
            shared: Arc::new(Shared {
                history: Mutex::new(History {
                    columns: vec![Column::default(); HISTORY_COLUMNS],
                    next: 0,
                    written: 0,
                }),
                open: AtomicBool::new(false),
                gain_db: AtomicF32::new(0.0),
                latency: AtomicU32::new(0),
                sample_rate: AtomicF32::new(48_000.0),
            }),
            editor_state: editor::default_state(),
            gate: None,
            column_len: 240,
            column: Column::default(),
            column_filled: 0,
            pending: Vec::with_capacity(PENDING_COLUMNS),
        };
        // macOS allocates a mutex the first time it's locked, which must not be `process`.
        drop(plugin.shared.history.lock());
        plugin
    }
}

impl GatePlugin {
    fn new_column(&mut self) -> Column {
        Column { input: 0.0, output: 0.0, gain_db: 0.0, key_db: -200.0, open: false }
    }

    /// Hands the pending columns to the editor, unless it's reading them right now.
    fn publish(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        if let Ok(mut history) = self.shared.history.try_lock() {
            for column in self.pending.drain(..) {
                let next = history.next;
                history.columns[next] = column;
                history.next = (next + 1) % HISTORY_COLUMNS;
                history.written += 1;
            }
        }
    }
}

impl Plugin for GatePlugin {
    const NAME: &'static str = "Open Gate";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "https://github.com/hamelatoire-plugins/open-gate";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            aux_input_ports: &[new_nonzero_u32(2)],
            names: PortNames {
                layout: Some("Stereo"),
                main_input: None,
                main_output: None,
                aux_inputs: &["Sidechain"],
                aux_outputs: &[],
            },
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(1),
            aux_input_ports: &[new_nonzero_u32(1)],
            names: PortNames {
                layout: Some("Mono"),
                main_input: None,
                main_output: None,
                aux_inputs: &["Sidechain"],
                aux_outputs: &[],
            },
            ..AudioIOLayout::const_default()
        },
    ];

    type Editor = editor::Editor;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        editor::create(self.editor_state.clone(), self.params.clone(), self.shared.clone())
    }

    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        let sample_rate = buffer_config.sample_rate;
        let mut gate = Gate::new(sample_rate);
        gate.set(&self.params.settings());
        gate.reset();
        context.set_latency_samples(gate.latency() as u32);
        self.shared.latency.store(gate.latency() as u32, Ordering::Relaxed);
        self.shared.sample_rate.store(sample_rate, Ordering::Relaxed);
        self.gate = Some(gate);
        self.column_len = (sample_rate / COLUMNS_PER_SECOND).round().max(1.0) as usize;
        self.column = self.new_column();
        self.column_filled = 0;
        true
    }

    fn reset(&mut self) {
        if let Some(gate) = self.gate.as_mut() {
            gate.reset();
        }
        self.pending.clear();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let Some(mut gate) = self.gate.take() else {
            return ProcessStatus::Normal;
        };
        let settings = self.params.settings();
        gate.set(&settings);

        let external = self.params.external.value();
        let sidechain = aux.inputs.first().map(|b| b.as_slice_immutable());
        let sidechain = sidechain.filter(|channels| external && !channels.is_empty());
        let drawing = self.editor_state.is_open();
        let mut frame = None;

        let channels = buffer.channels().min(MAX_CHANNELS);
        let samples = buffer.as_slice();
        for i in 0..samples.first().map_or(0, |c| c.len()) {
            let mut audio = [0.0; MAX_CHANNELS];
            for (c, sample) in audio.iter_mut().enumerate().take(channels) {
                *sample = samples[c][i];
            }
            let mut key = audio;
            if let Some(sc) = sidechain {
                for (c, sample) in key.iter_mut().enumerate().take(channels) {
                    *sample = sc[c.min(sc.len() - 1)][i];
                }
            }
            let f = gate.process(&mut audio[..channels], &key[..channels]);
            for (c, &sample) in audio.iter().enumerate().take(channels) {
                samples[c][i] = sample;
            }
            frame = Some(f);

            if drawing {
                let column = &mut self.column;
                column.input = column.input.max(f.input);
                column.output = column.output.max(f.output);
                column.gain_db = if self.column_filled == 0 { f.gain_db } else { column.gain_db.min(f.gain_db) };
                column.key_db = column.key_db.max(f.key_db);
                column.open |= f.open;
                self.column_filled += 1;
                if self.column_filled >= self.column_len {
                    if self.pending.len() < PENDING_COLUMNS {
                        self.pending.push(self.column);
                    }
                    self.column = self.new_column();
                    self.column_filled = 0;
                }
            }
        }
        if let Some(f) = frame {
            self.shared.open.store(f.open, Ordering::Relaxed);
            self.shared.gain_db.store(f.gain_db, Ordering::Relaxed);
        }
        if drawing {
            self.publish();
        }
        self.gate = Some(gate);
        ProcessStatus::Normal
    }
}

impl ClapPlugin for GatePlugin {
    const CLAP_ID: &'static str = "com.hamelatoire.gate";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A noise gate and downward expander with sidechain, hold and lookahead");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Gate,
        ClapFeature::Expander,
        ClapFeature::Mono,
        ClapFeature::Stereo,
    ];
}

impl Vst3Plugin for GatePlugin {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireGate1";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Dynamics];
}

nice_export_clap!(GatePlugin);
nice_export_vst3!(GatePlugin);

#[cfg(test)]
mod tests {
    use super::*;

    /// Sets a parameter the way a host does.
    fn set_plain<P: Param>(param: &P, value: P::Plain) {
        // SAFETY: the parameter outlives the call, and nothing else reads it meanwhile.
        unsafe { param.as_ptr()._internal_set_normalized_value(param.preview_normalized(value)) };
    }

    #[test]
    fn simple_view_flags_hidden_controls_that_shape_the_sound() {
        let params = GateParams::default();
        assert!(params.hidden_changes().is_empty());
        set_plain(&params.hold, 200.0);
        set_plain(&params.lookahead, 5.0);
        assert_eq!(params.hidden_changes(), ["Hold", "Lookahead"]);
        // Hysteresis means nothing to the expander.
        set_plain(&params.hysteresis, 12.0);
        assert_eq!(params.hidden_changes(), ["Hysteresis", "Hold", "Lookahead"]);
        set_plain(&params.mode, Mode::Expander);
        assert_eq!(params.hidden_changes(), ["Hold", "Lookahead"]);
        // Controls the simple view shows don't count.
        set_plain(&params.threshold, -30.0);
        set_plain(&params.ratio, 4.0);
        assert_eq!(params.hidden_changes().len(), 2);
    }

    /// Sets every parameter a preset sets, the way a host does.
    fn load(params: &GateParams, preset: &presets::Preset) {
        for (id, ptr, _) in params.param_map() {
            // SAFETY: the parameters outlive the call, and nothing else reads them meanwhile.
            unsafe {
                if let Some(t) = preset.target(&id, ptr) {
                    ptr._internal_set_normalized_value(t);
                }
            }
        }
    }

    #[test]
    fn nan_free_through_every_preset() {
        for preset in &presets::PRESETS {
            let params = GateParams::default();
            load(&params, preset);
            let mut gate = Gate::new(48_000.0);
            gate.set(&params.settings());
            gate.reset();
            let (mut lowest, mut highest) = (0.0f32, f32::NEG_INFINITY);
            // A loud tone and silence in turns, so every preset both opens and closes.
            for i in 0..96_000 {
                let burst = if (i / 12_000) % 2 == 0 { 1.0 } else { 0.0 };
                let x = burst * (i as f32 * 0.03).sin();
                let mut audio = [x, -0.5 * x];
                let frame = gate.process(&mut audio, &[x, -0.5 * x]);
                assert!(audio.iter().all(|v| v.is_finite()), "{}: {audio:?} at {i}", preset.name);
                lowest = lowest.min(frame.gain_db);
                highest = highest.max(frame.gain_db);
            }
            assert!(lowest < -6.0, "{} never turns down: {lowest} dB", preset.name);
            assert!(highest > -0.5, "{} never opens: {highest} dB", preset.name);
        }
    }

    #[test]
    fn presets_name_real_parameters_in_range() {
        let params = GateParams::default();
        let map = params.param_map();
        let names: Vec<_> = presets::PRESETS.iter().map(|p| p.name).collect();
        let unique: std::collections::BTreeSet<_> = names.iter().collect();
        assert_eq!(names.len(), unique.len(), "{names:?}");
        for preset in &presets::PRESETS {
            for &(id, plain) in preset.values {
                assert!(!presets::KEPT.contains(&id), "{}: sets kept {id}", preset.name);
                let (_, ptr, _) = map
                    .iter()
                    .find(|(i, _, _)| i == id)
                    .unwrap_or_else(|| panic!("{}: no parameter {id}", preset.name));
                let back = unsafe { ptr.preview_plain(ptr.preview_normalized(plain)) };
                assert!((back - plain).abs() <= plain.abs() * 1e-3 + 1e-3, "{}: {id} = {plain} comes back as {back}", preset.name);
            }
        }
    }

    #[test]
    fn an_applied_preset_is_recognised_until_a_knob_moves() {
        let params = GateParams::default();
        assert!(presets::current(&params).is_none());
        for preset in &presets::PRESETS {
            load(&params, preset);
            assert_eq!(presets::current(&params).map(|p| p.name), Some(preset.name));
            // The kept controls don't count.
            set_plain(&params.external, true);
            set_plain(&params.listen, true);
            assert_eq!(presets::current(&params).map(|p| p.name), Some(preset.name));
        }
        set_plain(&params.threshold, -33.3);
        assert!(presets::current(&params).is_none());
    }

    /// clap-validator's `param-conversions`: every parameter reads back what it shows.
    #[test]
    fn every_parameter_reads_back_its_own_text() {
        let params = GateParams::default();
        for (id, ptr, _) in params.param_map() {
            for step in 0..=200 {
                let normalized = step as f32 / 200.0;
                // SAFETY: the parameters outlive the call.
                let (text, back) = unsafe {
                    let text = ptr.normalized_value_to_string(normalized, true);
                    (text.clone(), ptr.string_to_normalized_value(&text))
                };
                let back = back.unwrap_or_else(|| panic!("{id}: can't read back {text:?}"));
                // Shown values are rounded, so compare what they show.
                let again = unsafe { ptr.normalized_value_to_string(back, true) };
                assert_eq!(again, text, "{id}");
            }
        }
    }

    #[test]
    fn the_view_is_saved_with_the_session() {
        let params = GateParams::default();
        params.advanced_view.store(true, Ordering::Relaxed);
        let saved = params.serialize_fields();
        let loaded = GateParams::default();
        assert!(!loaded.advanced_view.load(Ordering::Relaxed));
        loaded.deserialize_fields(&saved);
        assert!(loaded.advanced_view.load(Ordering::Relaxed));
    }
}
