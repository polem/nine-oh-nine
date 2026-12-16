//! Reference values come from `spice/snare.cir` (ngspice-47), measured from the hit, all knobs 0.5
//! unless stated. VCO pitch and rail tests live next to the model in `src/snare.rs`.

use tr909::snare::Snare;
use tr909::voice::accent_dac_volts;
use tr909::{NoiseGenerator, Voice};

const SR: f64 = 48_000.0;

fn render_hit(code: u8, snappy: f64, noise: &mut impl FnMut() -> f64) -> Vec<f64> {
    let mut snare = Snare::new(SR);
    snare.set_knob(3, snappy);
    Voice::trigger(&mut snare, 0, accent_dac_volts(code));
    (0..(0.3 * SR) as usize).map(|_| snare.process(noise())).collect()
}

fn rms(samples: &[f64], from_ms: f64, to_ms: f64) -> f64 {
    let window = &samples[(from_ms / 1000.0 * SR) as usize..(to_ms / 1000.0 * SR) as usize];
    (window.iter().map(|s| s * s).sum::<f64>() / window.len() as f64).sqrt()
}

fn peak(samples: &[f64]) -> f64 {
    samples.iter().fold(0.0, |m: f64, s| m.max(s.abs()))
}

fn assert_close(actual: f64, expected: f64, tolerance: f64) {
    assert!((actual / expected - 1.0).abs() < tolerance, "{actual} vs reference {expected}");
}

/// Noise off (constant NOISE level), accent code 10. 8% covers the model's VCOs running 1-5% ahead
/// of ngspice's in the first cycles, which moves energy between neighbouring windows.
#[test]
fn body_envelope_follows_the_reference() {
    let hit = render_hit(10, 0.5, &mut || 7.5);

    assert_close(rms(&hit, 2.0, 5.0), 0.3610, 0.08);
    assert_close(rms(&hit, 5.0, 10.0), 0.4226, 0.08);
    assert_close(rms(&hit, 10.0, 30.0), 0.2459, 0.08);
    assert_close(rms(&hit, 30.0, 100.0), 0.0685, 0.08);
}

/// Noise off. IC34b's x3.13 accent reaches the VCAs' envelopes through Q41: ngspice peaks at 0.703,
/// 1.868 and 3.996 V for codes 10, 21 and 47. 3% covers the model's envelope diode drops.
#[test]
fn accent_code_scales_the_level_like_the_reference() {
    assert_close(peak(&render_hit(10, 0.5, &mut || 7.5)), 0.703, 0.03);
    assert_close(peak(&render_hit(21, 0.5, &mut || 7.5)), 1.868, 0.03);
    assert_close(peak(&render_hit(47, 0.5, &mut || 7.5)), 3.996, 0.03);
}

/// Real noise (ngspice: uniform source with the LFSR's 7.5 V deviation, clocked at 300 kHz), code 10.
/// 30-100 ms after the hit the snappy dominates: ngspice gives 0.175 V RMS at SNAPPY 1 and
/// 0.068 V at SNAPPY 0 (the body alone). 15% covers two different random sequences over a 70 ms window.
#[test]
fn snappy_adds_the_reference_noise_energy() {
    let mut noise = NoiseGenerator::new(SR);
    let full = render_hit(10, 1.0, &mut || noise.next());
    let mut noise = NoiseGenerator::new(SR);
    let none = render_hit(10, 0.0, &mut || noise.next());

    assert_close(rms(&full, 30.0, 100.0), 0.175, 0.15);
    assert_close(rms(&none, 30.0, 100.0), 0.068, 0.15);
}
