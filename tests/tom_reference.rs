//! Reference values come from `spice/tom.cir` (ngspice-47, NOISE held at 7.5 V), measured from the hit.
//! The first 2 ms (TRIG) are left out: what the VCOs do there depends on their free-running phase.

use tr909::tom::{Knobs, Tom, TomKind};

const SR: f64 = 48_000.0;
const NOISE_OFF: f64 = 7.5;

fn render_hit(kind: TomKind, knobs: Knobs) -> Vec<f64> {
    let mut tom = Tom::new(SR, kind);
    tom.set_knobs(knobs);
    tom.trigger();
    (0..(0.6 * SR) as usize).map(|_| tom.process(NOISE_OFF)).collect()
}

fn window(samples: &[f64], from_ms: f64, to_ms: f64) -> &[f64] {
    &samples[(from_ms / 1000.0 * SR) as usize..(to_ms / 1000.0 * SR) as usize]
}

/// Mean rate of upward zero crossings across the window.
fn frequency(samples: &[f64]) -> f64 {
    let up: Vec<f64> = (1..samples.len())
        .filter(|&i| samples[i - 1] < 0.0 && samples[i] >= 0.0)
        .map(|i| i as f64 - samples[i] / (samples[i] - samples[i - 1]))
        .collect();
    SR * (up.len() - 1) as f64 / (up[up.len() - 1] - up[0])
}

fn rms(samples: &[f64]) -> f64 {
    (samples.iter().map(|s| s * s).sum::<f64>() / samples.len() as f64).sqrt()
}

fn assert_close(actual: f64, expected: f64, tolerance: f64) {
    assert!((actual / expected - 1.0).abs() < tolerance, "{actual} vs reference {expected}");
}

// Pitch within 1% (measured +0.1..+0.2%). Level within 3%: the model runs 1.5-2% hot, mostly where
// the VCAs' gain is steep in base drive as the envelopes run down.

#[test]
fn each_tom_rings_at_its_reference_pitch_from_100_to_200_ms() {
    let knobs = Knobs { tune: 0.5, level: 0.5, decay: 0.5, accent: 10.0 };

    assert_close(frequency(window(&render_hit(TomKind::Low, knobs), 100.0, 200.0)), 96.8, 0.01);
    assert_close(frequency(window(&render_hit(TomKind::Mid, knobs), 100.0, 200.0)), 120.1, 0.01);
    assert_close(frequency(window(&render_hit(TomKind::High, knobs), 100.0, 200.0)), 141.1, 0.01);
}

#[test]
fn low_tom_envelope_follows_the_reference() {
    let hit = render_hit(TomKind::Low, Knobs { tune: 0.5, level: 0.5, decay: 0.5, accent: 10.0 });

    assert_close(rms(window(&hit, 30.0, 100.0)), 1.0898, 0.03);
    assert_close(rms(window(&hit, 100.0, 200.0)), 0.5961, 0.03);
    assert_close(rms(window(&hit, 200.0, 300.0)), 0.2522, 0.03);
}

#[test]
fn decay_at_minimum_shortens_the_low_tom_like_the_reference() {
    let hit = render_hit(TomKind::Low, Knobs { tune: 0.5, level: 0.5, decay: 0.0, accent: 10.0 });

    assert_close(rms(window(&hit, 100.0, 200.0)), 0.2920, 0.03);
    assert_close(rms(window(&hit, 200.0, 300.0)), 0.0628, 0.03);
}
