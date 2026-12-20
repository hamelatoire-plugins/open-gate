//! Host compatibility checks (ADR 0019). Test-only: nothing here is built into the plugin.
//!
//! Each run drives the gate the way `GatePlugin::process` does: per host block the settings
//! are set, then each sample goes through the gate.

use crate::dsp::{Gate, Mains, Mode, Settings, MAX_LOOKAHEAD_MS};

const SR: f32 = 48_000.0;

/// A tone in bursts over hum, the right channel quieter, so the gate opens and closes.
fn input(sr: f32) -> Vec<[f32; 2]> {
    use std::f32::consts::TAU;
    (0..sr as usize)
        .map(|n| {
            let t = n as f32 / sr;
            let burst = if (t * 4.0) as usize % 2 == 0 { (-(t % 0.5) / 0.1).exp() } else { 0.0 };
            let x = 0.5 * burst * (TAU * 220.0 * t).sin() + 0.005 * (TAU * 50.0 * t).sin();
            [x, 0.7 * x]
        })
        .collect()
}

/// Every stage that keeps state: filters, hold, lookahead, ramps.
fn busy() -> Settings {
    Settings {
        threshold_db: -30.0,
        range_db: -40.0,
        lookahead_ms: 3.0,
        mains: Mains::Fifty,
        hpf_hz: 80.0,
        lpf_hz: 5000.0,
        link: 0.5,
        ..Settings::default()
    }
}

fn run(sr: f32, channels: usize, host_block: usize, s: &Settings) -> Vec<[f32; 2]> {
    let mut gate = Gate::new(sr);
    gate.set(s);
    gate.reset();
    let mut out = input(sr);
    for block in out.chunks_mut(host_block) {
        gate.set(s);
        for frame in block {
            let key = *frame;
            gate.process(&mut frame[..channels], &key[..channels]);
        }
    }
    out
}

/// Offline bounces and real-time playback use different block sizes.
#[test]
fn block_size_does_not_change_the_output() {
    for mode in [Mode::Gate, Mode::Expander] {
        let s = Settings { mode, ..busy() };
        for channels in [1, 2] {
            let reference = run(SR, channels, usize::MAX, &s);
            for block in [1, 7, 64, 100, 441, 480, 512, 1024, 4096] {
                assert!(run(SR, channels, block, &s) == reference, "{mode:?}, {channels} channels, block {block}");
            }
        }
    }
}

#[test]
fn every_common_sample_rate_gives_a_finite_signal_and_a_fixed_latency() {
    for sr in [44_100.0f32, 48_000.0, 88_200.0, 96_000.0, 192_000.0] {
        let out = run(sr, 2, 512, &busy());
        assert!(out.iter().flatten().all(|x| x.is_finite()), "{sr} Hz");
        assert!(out.iter().any(|f| f[0].abs() > 0.1), "{sr} Hz never opens");
        let expected = (MAX_LOOKAHEAD_MS / 1000.0 * sr).round() as usize;
        assert_eq!(Gate::new(sr).latency(), expected, "{sr} Hz");
    }
}
