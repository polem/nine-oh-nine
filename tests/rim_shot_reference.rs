//! Reference values come from `spice/rim_shot.cir` (ngspice-47), measured from the hit.
//! The rim shot uses no noise.

use std::f64::consts::PI;

use tr909::Voice;
use tr909::rim_shot::RimShot;

const SR: f64 = 48_000.0;

fn render_hit(level: f64, accent_volts: f64) -> Vec<f64> {
    let mut rim = RimShot::new(SR);
    rim.set_knob(0, level);
    rim.trigger(0, accent_volts);
    (0..(0.15 * SR) as usize).map(|_| rim.process(7.5)).collect()
}

/// Strongest 1 Hz DFT bin between `low` and `high` over the first 40 ms.
fn peak_frequency(samples: &[f64], low: u32, high: u32) -> f64 {
    let window = &samples[..(0.04 * SR) as usize];
    let magnitude = |hz: u32| {
        let w = 2.0 * PI * hz as f64 / SR;
        let (re, im) = window.iter().enumerate().fold((0.0, 0.0), |(re, im), (n, s)| {
            (re + s * (w * n as f64).cos(), im + s * (w * n as f64).sin())
        });
        re * re + im * im
    };
    (low..=high).max_by(|&a, &b| magnitude(a).total_cmp(&magnitude(b))).unwrap() as f64
}

fn rms(samples: &[f64], from_ms: f64, to_ms: f64) -> f64 {
    let window = &samples[(from_ms / 1000.0 * SR) as usize..(to_ms / 1000.0 * SR) as usize];
    (window.iter().map(|s| s * s).sum::<f64>() / window.len() as f64).sqrt()
}

fn assert_close(actual: f64, expected: f64, tolerance: f64) {
    assert!((actual / expected - 1.0).abs() < tolerance, "{actual} vs reference {expected}");
}

/// The bridged-T resonators F2, F1, F3; a 40 ms window resolves 25 Hz, the model lands within 1%.
#[test]
fn rings_at_the_three_reference_resonances() {
    let hit = render_hit(0.5, 10.0);

    assert_close(peak_frequency(&hit, 150, 320), 221.0, 0.02);
    assert_close(peak_frequency(&hit, 350, 700), 490.0, 0.02);
    assert_close(peak_frequency(&hit, 700, 1500), 1046.0, 0.02);
}

/// F1 and F3 sit on the op-amp rails during the first 10 ms; leaving the rail is abrupt in the model
/// and soft in ngspice's clamp, probably why the model is ~4% low there.
#[test]
fn body_level_follows_the_reference() {
    let hit = render_hit(0.5, 10.0);

    assert_close(rms(&hit, 0.0, 2.0), 2.621, 0.04);
    assert_close(rms(&hit, 2.0, 10.0), 2.273, 0.06);
}

/// The ENV (C119) discharge through Q65's base sets the decay; the model is within 4% of ngspice.
#[test]
fn decays_like_the_reference() {
    let hit = render_hit(0.5, 10.0);

    assert_close(rms(&hit, 10.0, 20.0), 1.555, 0.05);
    assert_close(rms(&hit, 20.0, 40.0), 0.3805, 0.05);
    assert_close(rms(&hit, 40.0, 80.0), 0.0245, 0.08);
}
