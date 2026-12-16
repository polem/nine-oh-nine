//! Reference values come from `spice/snare.cir` (ngspice-47), measured from the hit, all knobs 0.5
//! unless stated, accent 10 V. VCO pitch and rail tests live next to the model in `src/snare.rs`.

use tr909::snare::Snare;
use tr909::{NoiseGenerator, Voice};

const SR: f64 = 48_000.0;

fn render_hit(snappy: f64, noise: &mut impl FnMut() -> f64) -> Vec<f64> {
    let mut snare = Snare::new(SR);
    snare.set_knob(3, snappy);
    Voice::trigger(&mut snare, 0, 10.0);
    (0..(0.3 * SR) as usize).map(|_| snare.process(noise())).collect()
}

fn rms(samples: &[f64], from_ms: f64, to_ms: f64) -> f64 {
    let window = &samples[(from_ms / 1000.0 * SR) as usize..(to_ms / 1000.0 * SR) as usize];
    (window.iter().map(|s| s * s).sum::<f64>() / window.len() as f64).sqrt()
}

fn assert_close(actual: f64, expected: f64, tolerance: f64) {
    assert!((actual / expected - 1.0).abs() < tolerance, "{actual} vs reference {expected}");
}

/// Noise off (constant NOISE level). 5% covers the model's 1-3% sharp VCOs moving energy between windows.
#[test]
fn body_envelope_follows_the_reference() {
    let hit = render_hit(0.5, &mut || 7.5);

    assert_close(rms(&hit, 2.0, 5.0), 1.975, 0.05);
    assert_close(rms(&hit, 5.0, 10.0), 2.295, 0.05);
    assert_close(rms(&hit, 10.0, 30.0), 1.307, 0.05);
    assert_close(rms(&hit, 30.0, 100.0), 0.369, 0.05);
}

/// Real noise (ngspice: uniform source with the LFSR's 7.5 V deviation). 100-200 ms after the hit the
/// body has decayed: ngspice (noise clocked at 300 kHz) gives 0.265 V RMS at SNAPPY 1 and 0.023 V at SNAPPY 0. 15% covers two
/// different random sequences over a 100 ms window.
#[test]
fn snappy_adds_the_reference_noise_energy() {
    let mut noise = NoiseGenerator::new(SR);
    let full = render_hit(1.0, &mut || noise.next());
    let mut noise = NoiseGenerator::new(SR);
    let none = render_hit(0.0, &mut || noise.next());

    assert_close(rms(&full, 100.0, 200.0), 0.265, 0.15);
    assert_close(rms(&none, 100.0, 200.0), 0.023, 0.15);
}
