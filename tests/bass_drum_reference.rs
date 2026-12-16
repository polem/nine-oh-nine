//! Reference values come from `spice/bd.cir` (ngspice-47), measured from the hit.
//! The model runs ~2% sharp: the ngspice op-amp's slew delays the comparator, the model's does not.

use tr909::{BassDrum, Knobs, NoiseGenerator};

const SR: f64 = 48_000.0;

fn render_hit(knobs: Knobs) -> Vec<f64> {
    let mut drum = BassDrum::new(SR, knobs);
    let mut noise = NoiseGenerator::new(SR);
    drum.trigger();
    (0..(0.6 * SR) as usize).map(|_| drum.process(noise.next())).collect()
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

#[test]
fn settles_at_the_reference_rest_pitch() {
    let hit = render_hit(Knobs { tune: 0.5, decay: 0.75, attack: 1.0, level: 0.5, accent: 10.0 });

    assert_close(frequency_at(&hit, 99.0), 55.0, 0.03);
}

#[test]
fn pitch_sweeps_down_from_the_hit_like_the_reference() {
    let hit = render_hit(Knobs { tune: 0.5, decay: 0.75, attack: 1.0, level: 0.5, accent: 10.0 });

    assert_close(frequency_at(&hit, 4.0), 108.6, 0.04);
    assert_close(frequency_at(&hit, 9.0), 71.6, 0.04);
}

#[test]
fn amplitude_envelope_follows_the_reference() {
    let hit = render_hit(Knobs { tune: 0.5, decay: 0.75, attack: 0.0, level: 0.5, accent: 10.0 });

    assert_close(rms(&hit, 3.0, 9.0), 1.498, 0.03);
    assert_close(rms(&hit, 29.0, 99.0), 0.636, 0.03);
    assert_close(rms(&hit, 99.0, 299.0), 0.119, 0.05);
}
