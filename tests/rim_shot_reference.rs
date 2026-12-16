//! Reference values come from `spice/rim_shot.cir` (ngspice-47), measured from the hit, LEVEL 0.5,
//! output at IC50a. The rim shot uses no noise.

use std::f64::consts::PI;

use tr909::Voice;
use tr909::rim_shot::RimShot;
use tr909::voice::accent_dac_volts;

const SR: f64 = 48_000.0;

fn render_hit(accent_code: u8) -> Vec<f64> {
    let mut rim = RimShot::new(SR);
    rim.set_knob(0, 0.5);
    rim.trigger(0, accent_dac_volts(accent_code));
    (0..(0.15 * SR) as usize)
        .map(|_| rim.process(7.5))
        .collect()
}

/// Strongest 1 Hz DFT bin between `low` and `high` over the first 40 ms.
fn peak_frequency(samples: &[f64], low: u32, high: u32) -> f64 {
    let window = &samples[..(0.04 * SR) as usize];
    let magnitude = |hz: u32| {
        let w = 2.0 * PI * hz as f64 / SR;
        let (re, im) = window
            .iter()
            .enumerate()
            .fold((0.0, 0.0), |(re, im), (n, s)| {
                (re + s * (w * n as f64).cos(), im + s * (w * n as f64).sin())
            });
        re * re + im * im
    };
    (low..=high)
        .max_by(|&a, &b| magnitude(a).total_cmp(&magnitude(b)))
        .unwrap() as f64
}

fn rms(samples: &[f64], from_ms: f64, to_ms: f64) -> f64 {
    let window = &samples[(from_ms / 1000.0 * SR) as usize..(to_ms / 1000.0 * SR) as usize];
    (window.iter().map(|s| s * s).sum::<f64>() / window.len() as f64).sqrt()
}

fn assert_close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual / expected - 1.0).abs() < tolerance,
        "{actual} vs reference {expected}"
    );
}

/// The bridged-T resonators F2, F1, F3; a 40 ms window resolves 25 Hz, the model lands within 2%.
#[test]
fn rings_at_the_three_reference_resonances() {
    let hit = render_hit(10);

    assert_close(peak_frequency(&hit, 150, 320), 218.0, 0.02);
    assert_close(peak_frequency(&hit, 350, 700), 492.0, 0.02);
    assert_close(peak_frequency(&hit, 700, 1500), 1048.0, 0.02);
}

/// Taken at IC50a, after Q65. 10% in 10-20 ms: ENV rests at 0.18 V in ngspice and at 0 V in the
/// model, probably why Q65 closes sooner there as ENV runs down.
#[test]
fn output_at_ic50a_follows_the_reference() {
    let hit = render_hit(10);

    assert_close(rms(&hit, 0.0, 2.0), 0.5043, 0.04);
    assert_close(rms(&hit, 2.0, 10.0), 0.4034, 0.03);
    assert_close(rms(&hit, 10.0, 20.0), 0.1673, 0.10);
    assert_close(rms(&hit, 20.0, 40.0), 0.0316, 0.06);
}

/// Code 47 drives IC48b to 11.7 V instead of 2.5 V: ENV, hence Q65's conductance, scales with it.
#[test]
fn accented_hit_is_louder_like_the_reference() {
    let hit = render_hit(47);

    assert_close(rms(&hit, 0.0, 40.0), 0.6986, 0.03);
}
