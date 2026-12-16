//! Reference values come from `spice/tom.cir` (ngspice-47, NOISE held at 7.5 V, accent DAC code 47), measured from the hit.
//! Both run 201 ms before the hit so the free-running VCOs and the TOM NOISE filter settle.

use tr909::tom::Toms;
use tr909::voice::accent_dac_volts;
use tr909::Voice;

const SR: f64 = 48_000.0;
const NOISE_OFF: f64 = 7.5;
const LOW: usize = 0;
const MID: usize = 1;
const HIGH: usize = 2;

fn render_hit(tom: usize, decay: f64) -> Vec<f64> {
    let mut toms = Toms::new(SR);
    toms.set_knob(tom * 3 + 2, decay);
    for _ in 0..(0.201 * SR) as usize {
        toms.process(NOISE_OFF);
    }
    toms.trigger(tom, accent_dac_volts(47));
    (0..(0.4 * SR) as usize).map(|_| toms.process(NOISE_OFF)).collect()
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

// Pitch within 1% (measured +0.2..+0.3%). Level within 5%: the model runs 1-4% hot, mostly where
// the VCAs' gain is steep in base drive as the envelopes run down.

#[test]
fn each_tom_rings_at_its_reference_pitch_from_100_to_200_ms() {
    assert_close(frequency(window(&render_hit(LOW, 0.5), 100.0, 200.0)), 96.76, 0.01);
    assert_close(frequency(window(&render_hit(MID, 0.5), 100.0, 200.0)), 118.28, 0.01);
    assert_close(frequency(window(&render_hit(HIGH, 0.5), 100.0, 200.0)), 140.93, 0.01);
}

#[test]
fn low_tom_envelope_follows_the_reference() {
    let hit = render_hit(LOW, 0.5);

    assert_close(rms(window(&hit, 10.0, 30.0)), 1.4316, 0.05);
    assert_close(rms(window(&hit, 30.0, 100.0)), 1.2494, 0.05);
    assert_close(rms(window(&hit, 100.0, 200.0)), 0.6895, 0.05);
}

#[test]
fn decay_at_minimum_shortens_the_low_tom_like_the_reference() {
    let hit = render_hit(LOW, 0.0);

    assert_close(rms(window(&hit, 100.0, 200.0)), 0.3566, 0.05);
    assert_close(rms(window(&hit, 200.0, 300.0)), 0.0889, 0.05);
}
