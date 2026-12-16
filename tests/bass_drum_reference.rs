//! Reference values come from `spice/bd.cir` (ngspice-47, noise source `dc 7.5`), measured from the
//! hit at TUNE 0.5, DECAY 0.75, LEVEL 0.5. Pitch is read from the output's rising zero crossings.

use tr909::voice::accent_dac_volts;
use tr909::{BassDrum, Knobs, noise};

const SR: f64 = 48_000.0;

fn render_hit(attack: f64, accent_code: u8) -> Vec<f64> {
    let knobs =
        Knobs { tune: 0.5, decay: 0.75, attack, level: 0.5, accent: accent_dac_volts(accent_code) };
    let mut drum = BassDrum::new(SR, knobs);
    drum.trigger();
    // A constant NOISE level carries no noise: C15 blocks it.
    (0..(0.3 * SR) as usize).map(|_| drum.process(noise::HIGH_VOLTS / 2.0)).collect()
}

fn frequency_at(samples: &[f64], ms_after_hit: f64) -> f64 {
    let start = (ms_after_hit / 1000.0 * SR) as usize;
    let up: Vec<usize> = (start..samples.len() - 1)
        .filter(|&i| samples[i] < 0.0 && samples[i + 1] >= 0.0)
        .take(2)
        .collect();
    SR / (up[1] - up[0]) as f64
}

fn rms(samples: &[f64], from_ms: f64, to_ms: f64) -> f64 {
    let window = &samples[(from_ms / 1000.0 * SR) as usize..(to_ms / 1000.0 * SR) as usize];
    (window.iter().map(|s| s * s).sum::<f64>() / window.len() as f64).sqrt()
}

fn assert_close(actual: f64, expected: f64, tolerance: f64) {
    assert!((actual / expected - 1.0).abs() < tolerance, "{actual} vs reference {expected}");
}

/// 2 %: one sample of period quantisation at 48 kHz is 0.1 %, the rest is the comparator model.
#[test]
fn settles_at_the_reference_rest_pitch() {
    let hit = render_hit(1.0, 21);

    assert_close(frequency_at(&hit, 99.0), 55.6, 0.02);
}

/// 4 %: the model's comparator flips on a fixed slew delay where ngspice's op-amp slews through
/// its swing, which shows most while ENV3 drives the ramp fast.
#[test]
fn pitch_sweeps_down_from_the_hit_like_the_reference() {
    let hit = render_hit(1.0, 21);

    assert_close(frequency_at(&hit, 9.0), 125.0, 0.04);
}

/// 5 %: the envelopes are integrated per sample (forward Euler on 0.6-0.7 ms time constants).
#[test]
fn amplitude_envelope_follows_the_reference() {
    let hit = render_hit(0.0, 21);

    assert_close(rms(&hit, 3.0, 9.0), 0.7718, 0.05);
    assert_close(rms(&hit, 29.0, 99.0), 0.5557, 0.05);
    assert_close(rms(&hit, 99.0, 299.0), 0.2139, 0.05);
}

/// Normal step (code 10), accented at TOTAL ACCENT 0 (21) and high (47): 7.4 and 7.5 dB steps in
/// ngspice. 5 % as above.
#[test]
fn accent_code_sets_the_output_level_like_the_reference() {
    assert_close(rms(&render_hit(1.0, 10), 3.0, 99.0), 0.2605, 0.05);
    assert_close(rms(&render_hit(1.0, 21), 3.0, 99.0), 0.6129, 0.05);
    assert_close(rms(&render_hit(1.0, 47), 3.0, 99.0), 1.4607, 0.05);
}
