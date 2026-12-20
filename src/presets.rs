//! The factory presets (ADR 0013).
//!
//! A preset is a list of parameter values by ID, in plain units (switches 0 or 1, Mode by its
//! index: 0 Gate, 1 Expander). Any parameter a preset leaves out goes back to its default, so
//! applying a preset always lands on the same sound. The editor applies them through the host
//! like any other knob move, so they're undoable and automatable, and it shows a preset's name
//! for as long as every parameter still matches it.

use nice_plug::context::gui::GuiContext;
use nice_plug::prelude::*;

pub struct Preset {
    pub name: &'static str,
    pub description: &'static str,
    pub values: &'static [(&'static str, f32)],
}

const GATE: f32 = 0.0;
const EXPANDER: f32 = 1.0;

pub const PRESETS: [Preset; 8] = [
    Preset {
        name: "Tight Kick",
        description: "Shuts a kick mic hard between hits: the key only hears the lows, so snare and hat bleed can't open it, and 1.5 ms of lookahead keeps the beater's click",
        values: &[
            ("mode", GATE), ("threshold", -28.0), ("hysteresis", 6.0),
            ("attack", 0.05), ("hold", 40.0), ("release", 90.0),
            ("lookahead", 1.5), ("sc_lpf", 200.0),
        ],
    },
    Preset {
        name: "Snare with Room",
        description: "Opens on the snare and not the kick, then lets the ring and the room fade slowly, 18 dB down rather than gone so the kit still breathes",
        values: &[
            ("mode", GATE), ("threshold", -26.0), ("hysteresis", 8.0), ("range", -18.0),
            ("attack", 0.2), ("hold", 60.0), ("release", 250.0),
            ("lookahead", 1.0), ("sc_hpf", 150.0), ("sc_lpf", 8000.0),
        ],
    },
    Preset {
        name: "Tom Bleed Cleanup",
        description: "Turns tom mics down 20 dB between fills. A long hold and release keep each tom's ring, and the key ignores the cymbals",
        values: &[
            ("mode", GATE), ("threshold", -32.0), ("hysteresis", 10.0), ("range", -20.0),
            ("attack", 0.5), ("hold", 120.0), ("release", 400.0),
            ("lookahead", 2.0), ("sc_hpf", 60.0), ("sc_lpf", 1500.0),
        ],
    },
    Preset {
        name: "Vocal Noise Floor",
        description: "A soft expander that sinks the room, headphone spill and breaths between phrases without chopping word endings",
        values: &[
            ("mode", EXPANDER), ("threshold", -50.0), ("ratio", 2.5), ("range", -15.0),
            ("attack", 2.0), ("hold", 80.0), ("release", 250.0),
            ("sc_hpf", 100.0),
        ],
    },
    Preset {
        name: "Gentle Expander",
        description: "A 1:1.5 downward expander for a bus or a whole mix: quiet passages get a little quieter and the noise floor drops by up to 10 dB",
        values: &[
            ("mode", EXPANDER), ("threshold", -40.0), ("ratio", 1.5), ("range", -10.0),
            ("attack", 5.0), ("hold", 50.0), ("release", 300.0),
        ],
    },
    Preset {
        name: "Guitar Amp Hiss",
        description: "Cuts amp hiss and hum when the guitar stops, fast enough for tight riffs. The key's low-pass stops the hiss itself from holding it open",
        values: &[
            ("mode", GATE), ("threshold", -48.0), ("hysteresis", 10.0), ("range", -30.0),
            ("attack", 1.0), ("hold", 100.0), ("release", 120.0),
            ("sc_lpf", 4000.0),
        ],
    },
    Preset {
        name: "Gated Reverb Chop",
        description: "On a drum reverb, keyed from the dry drum through External sidechain: the tail stays full while the hold runs, then stops dead",
        values: &[
            ("mode", GATE), ("threshold", -24.0), ("hysteresis", 3.0),
            ("attack", 0.05), ("hold", 180.0), ("release", 15.0),
        ],
    },
    Preset {
        name: "Duck Under Kick",
        description: "Flipped into a ducker: turns a bass or pad down 9 dB on each kick. Route the kick to the sidechain input and switch on External",
        values: &[
            ("mode", GATE), ("threshold", -30.0), ("hysteresis", 6.0), ("range", -9.0),
            ("attack", 2.0), ("hold", 20.0), ("release", 180.0),
            ("sc_lpf", 200.0), ("flip", 1.0),
        ],
    },
];

/// The parameters a preset doesn't set itself: the external sidechain switch, which depends on
/// what the session routes to the plugin, the mains filter, which depends on the country and
/// the rig, and Listen, which is for monitoring, not the sound.
pub const KEPT: [&str; 3] = ["external", "listen", "sc_mains"];

impl Preset {
    /// The normalized value this preset gives the parameter, or `None` for one it keeps.
    ///
    /// # Safety
    ///
    /// `param` must point into parameters that are still alive.
    pub unsafe fn target(&self, id: &str, param: ParamPtr) -> Option<f32> {
        if KEPT.contains(&id) {
            return None;
        }
        unsafe {
            Some(match self.values.iter().find(|(i, _)| *i == id) {
                Some(&(_, plain)) => param.preview_normalized(plain),
                None => param.default_normalized_value(),
            })
        }
    }

    /// Whether every parameter matches this preset.
    pub fn matches(&self, params: &dyn Params) -> bool {
        params.param_map().into_iter().all(|(id, ptr, _)| unsafe {
            self.target(&id, ptr).is_none_or(|t| (ptr.unmodulated_normalized_value() - t).abs() < 1e-4)
        })
    }

    /// Sets every parameter through the host, as one gesture per parameter.
    pub fn apply(&self, params: &dyn Params, gui: &GuiContext) {
        for (id, ptr, _) in params.param_map() {
            unsafe {
                if let Some(t) = self.target(&id, ptr) {
                    gui.raw_begin_set_parameter(ptr);
                    gui.raw_set_parameter_normalized(ptr, t);
                    gui.raw_end_set_parameter(ptr);
                }
            }
        }
    }
}

/// The preset the parameters match, if any.
pub fn current(params: &dyn Params) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.matches(params))
}
